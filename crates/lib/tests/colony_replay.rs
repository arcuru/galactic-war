use galactic_war::config::GalaxyConfig;
use galactic_war::{Coords, Details, EventCallback, Galaxy, Resources, StructureType};

const SITE: Coords = Coords { x: 0, y: 0 };
const MINE: StructureType = StructureType::AsteroidMine;
const HARVESTER: StructureType = StructureType::WaterHarvester;
const COMPLETION: usize = 100;

#[derive(Debug, PartialEq)]
struct Observation {
    tick: usize,
    resources: Resources,
    mine_level: usize,
    harvester_level: usize,
    metal_production: usize,
    events: Vec<(usize, EventCallback, Option<StructureType>)>,
}

fn observe(galaxy: &mut Galaxy, tick: usize) -> Observation {
    let Details::System(info) = galaxy.get_details(tick, SITE, None).unwrap() else {
        panic!("expected system details");
    };
    assert_eq!(galaxy.get_tick(), tick);
    Observation {
        tick: galaxy.systems()[&SITE].get_current_tick(),
        resources: info.resources,
        mine_level: info.structures[&MINE],
        harvester_level: info.structures[&HARVESTER],
        metal_production: info.production.metal,
        events: info
            .events
            .into_iter()
            .map(|event| (event.completion, event.action, event.structure))
            .collect(),
    }
}

fn run(config: &GalaxyConfig, order_mine: bool) -> [Observation; 4] {
    let mut galaxy = Galaxy::new(config.clone(), 0);
    let initial = observe(&mut galaxy, 0);
    if order_mine {
        galaxy.build(0, SITE, MINE).unwrap();
    }
    let pending = observe(&mut galaxy, 0);
    let completed = observe(&mut galaxy, COMPLETION);
    let later = observe(&mut galaxy, 162);
    [initial, pending, completed, later]
}

fn one_site_blitz() -> GalaxyConfig {
    let mut config: GalaxyConfig =
        serde_yaml::from_str(include_str!("../../bin/galaxies/blitz.yaml")).unwrap();
    // Restrict generation to one possible site without changing the Blitz rules.
    config.system_count = 1;
    config.size.x = 0;
    config.size.y = 0;
    config
}

#[test]
fn fixed_tick_mine_replay() {
    let config = one_site_blitz();
    let first = run(&config, true);
    assert_eq!(first, run(&config, true));
    let [initial, pending, completed, later] = first;
    assert_eq!(initial.mine_level, 0);
    assert!(initial.events.is_empty());
    assert_eq!((pending.tick, pending.mine_level), (0, 0));
    assert_eq!(
        pending.events,
        [(COMPLETION, EventCallback::Build, Some(MINE))]
    );
    assert_eq!(pending.metal_production, initial.metal_production);
    assert_eq!(completed.tick, COMPLETION);
    assert_eq!(later.tick, 162);
    for observation in [completed, later] {
        assert_eq!(observation.mine_level, 1);
        assert!(observation.events.is_empty());
        assert!(observation.metal_production > initial.metal_production);
    }

    let [start, idle, at_completion, at_162] = run(&config, false);
    assert_eq!(start, initial);
    assert_eq!(idle, initial);
    for observation in [at_completion, at_162] {
        assert_eq!(observation.mine_level, 0);
        assert!(observation.events.is_empty());
        assert_eq!(observation.metal_production, initial.metal_production);
    }
}

#[test]
fn rejected_mine_order_advances_replay() {
    let config = one_site_blitz();
    let start = || {
        let mut galaxy = Galaxy::new(config.clone(), 0);
        galaxy.build(0, SITE, MINE).unwrap();
        galaxy
    };
    let before_completion = COMPLETION - 1;

    // A details read would advance the system too, so issue the order first.
    let mut rejected = start();
    assert_eq!(
        rejected.build(before_completion, SITE, MINE).unwrap_err(),
        "Already building a structure"
    );
    let mut read = start();
    observe(&mut read, before_completion);
    let omitted = start();

    let [rejected, read, omitted] = [rejected, read, omitted]
        .map(|mut galaxy| [observe(&mut galaxy, COMPLETION), observe(&mut galaxy, 162)]);
    assert_eq!(rejected, read);
    assert_ne!(
        rejected[0].resources.metal, omitted[0].resources.metal,
        "omitting the tick-99 input should change metal at Mine completion"
    );
    for trace in [rejected, read, omitted] {
        for (observation, tick) in trace.into_iter().zip([COMPLETION, 162]) {
            assert_eq!((observation.tick, observation.mine_level), (tick, 1));
            assert!(observation.events.is_empty());
        }
    }
}

#[test]
fn same_tick_build_replay_depends_on_input_order() {
    let config = one_site_blitz();
    let replay = |first, second| {
        let mut galaxy = Galaxy::new(config.clone(), 0);
        galaxy.build(0, SITE, first).unwrap();
        assert_eq!(
            galaxy.build(0, SITE, second).unwrap_err(),
            "Already building a structure"
        );
        [observe(&mut galaxy, 0), observe(&mut galaxy, COMPLETION)]
    };

    let mine_first = replay(MINE, HARVESTER);
    let harvester_first = replay(HARVESTER, MINE);
    assert_eq!(mine_first, replay(MINE, HARVESTER));
    assert_eq!(harvester_first, replay(HARVESTER, MINE));
    // Both level-one orders have the same cost in Blitz.
    assert_eq!(mine_first[0].resources, harvester_first[0].resources);

    for ([pending, completed], winner, levels) in [
        (mine_first, MINE, (1, 0)),
        (harvester_first, HARVESTER, (0, 1)),
    ] {
        assert_eq!(pending.tick, 0);
        assert_eq!((pending.mine_level, pending.harvester_level), (0, 0));
        assert_eq!(
            pending.events,
            [(COMPLETION, EventCallback::Build, Some(winner))]
        );
        assert_eq!(completed.tick, COMPLETION);
        assert_eq!((completed.mine_level, completed.harvester_level), levels);
        assert!(completed.events.is_empty());
    }
}
