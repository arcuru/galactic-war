use std::path::Path;

use eidetica::{
    Instance, NewAccount,
    backend::database::Sqlite,
    crdt::{Doc, doc::Value},
    store::{DocStore, DocStoreInit},
};
use galactic_war::{
    Coords, Event, EventCallback, Galaxy, Resources, StructureType, config::GalaxyConfig,
};

const BLITZ: &str = include_str!("../../../crates/bin/galaxies/blitz.yaml");
const MINE: StructureType = StructureType::AsteroidMine;

fn input(kind: &str, tick: i64) -> Doc {
    let mut record = Doc::new();
    record.set_literal("kind", kind);
    record.set_literal("tick", tick);
    record
}

fn trace() -> [Doc; 5] {
    let mut init = input("start", 0);
    init.set_literal("rules", BLITZ);
    init.set_literal("system_count", 1);
    for key in ["size.x", "size.y", "site.x", "site.y"] {
        init.set_literal(key, 0);
    }
    let mut order = input("build", 0);
    order.set_literal("structure", MINE.to_string());
    [
        init,
        order,
        input("details", 99),
        input("details", 100),
        input("details", 162),
    ]
}

fn number(doc: &Doc, key: &str) -> usize {
    doc.get_literal(key)
        .unwrap()
        .as_int()
        .unwrap()
        .try_into()
        .unwrap()
}

fn text<'a>(doc: &'a Doc, key: &str) -> &'a str {
    doc.get_literal(key).unwrap().as_text().unwrap()
}

async fn reopen(path: &Path, inputs: &[Doc]) -> eidetica::Result<Vec<Doc>> {
    let root = {
        let (_instance, mut user) = Instance::create_backend(
            Box::new(Sqlite::open(path).await?),
            NewAccount::passwordless("fixture"),
        )
        .await?;
        let (db, _) = user
            .new_database()
            .name("colony trace")
            .initialize_doc("inputs", Doc::new())
            .build()
            .await?;
        for (seq, record) in inputs.iter().enumerate() {
            let tx = db.new_transaction().await?;
            let store = tx.get_store::<DocStore>("inputs").await?;
            store
                .set_literal(format!("input.{seq}"), record.clone())
                .await?;
            store
                .set_literal("last.seq", i64::try_from(seq).unwrap())
                .await?;
            tx.commit().await?;
        }
        db.root_id().clone()
    }; // No writer-side handles (including the instance and backend) survive.
    assert!(std::fs::metadata(path).unwrap().len() > 0);

    let instance = Instance::open_backend(Box::new(Sqlite::open(path).await?)).await?;
    let user = instance.login_account("fixture", "").await?;
    let db = user.open_database(&root).await?;
    let doc = db
        .get_store_viewer::<DocStore>("inputs")
        .await?
        .get_all()
        .await?;
    let last = number(&doc, "last.seq");
    assert_eq!(
        doc.len(),
        last + 2,
        "expected only numbered records and last.seq"
    );
    Ok((0..=last)
        .map(|seq| match doc.get_literal(format!("input.{seq}")) {
            Some(Value::Doc(record)) => record.clone(),
            _ => panic!("missing or invalid input {seq}"),
        })
        .collect())
}

type QueueEntry = (usize, EventCallback, Option<StructureType>);

fn event(entry: &Event) -> QueueEntry {
    (entry.completion, entry.action.clone(), entry.structure)
}

#[derive(Debug, PartialEq)]
struct Step {
    ticks: (usize, usize),
    balances: Resources,
    levels: Vec<(StructureType, usize)>,
    queue: Vec<QueueEntry>,
    rate: Resources,
    accepted: Option<QueueEntry>,
}

fn snapshot(galaxy: &Galaxy, site: Coords, accepted: Option<QueueEntry>) -> Step {
    let system = &galaxy.systems()[&site];
    let tick = system.get_current_tick();
    Step {
        ticks: (galaxy.get_tick(), tick),
        balances: system.get_resources(),
        levels: system.get_structures(),
        queue: system.get_events().iter().map(event).collect(),
        // Observe without issuing another details input on the running simulation.
        rate: system.clone().get_production(tick, galaxy.get_config()),
        accepted,
    }
}

fn replay(inputs: &[Doc]) -> Vec<Step> {
    let (init, actions) = inputs.split_first().unwrap();
    assert_eq!(text(init, "kind"), "start");
    let mut config: GalaxyConfig = serde_yaml::from_str(text(init, "rules")).unwrap();
    config.system_count = number(init, "system_count");
    config.size.x = number(init, "size.x");
    config.size.y = number(init, "size.y");
    let site = Coords {
        x: number(init, "site.x"),
        y: number(init, "site.y"),
    };
    let mut galaxy = Galaxy::new(config, number(init, "tick"));
    assert_eq!(galaxy.systems().len(), 1);
    let mut steps = vec![snapshot(&galaxy, site, None)];
    for record in actions {
        let tick = number(record, "tick");
        let accepted = match text(record, "kind") {
            "build" => {
                let structure = text(record, "structure").parse().unwrap();
                Some(event(&galaxy.build(tick, site, structure).unwrap()))
            }
            "details" => {
                galaxy.get_details(tick, site, None).unwrap();
                None
            }
            kind => panic!("unknown input kind: {kind}"),
        };
        steps.push(snapshot(&galaxy, site, accepted));
    }
    steps
}

#[tokio::test]
async fn mine_trace_after_sqlite_reopen() -> eidetica::Result<()> {
    let inputs = trace();
    let uninterrupted = replay(&inputs);
    let dir = tempfile::tempdir().unwrap();
    let mut recovered = reopen(&dir.path().join("trace.sqlite"), &inputs).await?;
    assert_eq!(recovered.len(), inputs.len());
    for (seq, (actual, expected)) in recovered.iter().zip(&inputs).enumerate() {
        assert!(actual == expected, "recovered input {seq} differs");
    }
    let reopened = replay(&recovered);
    assert_eq!(reopened, uninterrupted, "replayed outcomes in input order");

    let pending = (100, EventCallback::Build, Some(MINE));
    assert_eq!(reopened[1].accepted.as_ref(), Some(&pending));
    for (step, (tick, metal, crew, water, level, metal_rate)) in reopened.iter().zip([
        (0, 225, 200, 250, 0, 6),
        (0, 215, 190, 240, 0, 6),
        (99, 215, 190, 240, 0, 6),
        (100, 215, 190, 240, 1, 66),
        (162, 217, 190, 240, 1, 66),
    ]) {
        assert_eq!(step.ticks, (tick, tick));
        assert_eq!(
            step.balances,
            Resources { metal, crew, water },
            "tick {tick}"
        );
        assert_eq!(
            step.rate,
            Resources {
                metal: metal_rate,
                crew: 5,
                water: 7
            },
            "tick {tick}"
        );
        assert!(step.levels.contains(&(MINE, level)), "tick {tick}");
    }
    assert!(reopened[0].queue.is_empty());
    for step in &reopened[1..=2] {
        assert_eq!(step.queue, std::slice::from_ref(&pending));
    }
    assert!(reopened[3..].iter().all(|step| step.queue.is_empty()));

    let omitted = recovered.remove(2);
    assert_eq!(omitted, input("details", 99));
    let mut without_99 = replay(&recovered);
    let at_100 = &mut without_99[2];
    assert_eq!(at_100.balances.metal, reopened[3].balances.metal + 1);
    at_100.balances.metal -= 1;
    assert_eq!(at_100, &reopened[3], "only metal differs at tick 100");
    Ok(())
}
