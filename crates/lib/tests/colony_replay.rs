use galactic_war::config::GalaxyConfig;
use galactic_war::{Coords, Details, EventCallback, Galaxy, Resources, StructureType};

const SITE: Coords = Coords { x: 0, y: 0 };
const MINE: StructureType = StructureType::AsteroidMine;
const COMPLETION: usize = 100;

#[derive(Debug, PartialEq)]
struct Observation {
    tick: usize,
    resources: Resources,
    mine_level: usize,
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

#[test]
fn fixed_tick_mine_replay() {
    let mut config: GalaxyConfig =
        serde_yaml::from_str(include_str!("../../bin/galaxies/blitz.yaml")).unwrap();
    // Restrict generation to one possible site without changing the Blitz rules.
    config.system_count = 1;
    config.size.x = 0;
    config.size.y = 0;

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
