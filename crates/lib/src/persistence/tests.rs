use super::*;
use crate::{AppState, Coords, EventCallback, Resources, StructureType, config::GalaxyConfig};
use sqlx::{
    Sqlite,
    pool::PoolConnection,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use std::{
    pin::Pin,
    task::{Context, Waker},
};
use tokio::time::timeout;

const NAME: &str = "autosave";
const SITE: Coords = Coords { x: 0, y: 0 };
const TICK: usize = 1;
const MINE: StructureType = StructureType::AsteroidMine;
const DEBIT: Resources = Resources {
    metal: 10,
    crew: 10,
    water: 10,
};

struct Fixture {
    url: String,
    db: Database,
    app: AppState,
    manager: PersistenceManager,
    before: Resources,
}

impl Fixture {
    async fn new(options: SqliteConnectOptions) -> Self {
        let url = format!("sqlite:{}", options.get_filename().display());
        let db = Database::connect(&url).await.unwrap();
        let app = AppState::new_test().await.unwrap();
        let manager = PersistenceManager::new(
            db.clone(),
            PersistenceConfig {
                // Drive one batch at a time through the same path the worker uses.
                enabled: false,
                ..Default::default()
            },
            Arc::downgrade(app.galaxies()),
        )
        .await
        .unwrap();
        let mut config: GalaxyConfig =
            serde_yaml::from_str(include_str!("../../../bin/galaxies/blitz.yaml")).unwrap();
        config.system_count = 1;
        config.size.x = 0;
        config.size.y = 0;
        db.create_galaxy(NAME, &serde_yaml::to_string(&config).unwrap(), 0)
            .await
            .unwrap();
        app.create_galaxy(NAME, &config, 0).await.unwrap();
        let before = {
            let mut galaxies = app.galaxies().lock().await;
            let galaxy = galaxies.get_mut(NAME).unwrap();
            galaxy.mark_all_dirty();
            let before = galaxy.systems()[&SITE].get_resources();
            assert_eq!(manager.save_all_dirty(&mut galaxies).await.unwrap(), 1);
            before
        };
        Self {
            url,
            db,
            app,
            manager,
            before,
        }
    }

    async fn batch(&self, db: &Database) {
        PersistenceManager::persist_galaxies_batch(
            db,
            vec![NAME.into()],
            &self.manager.galaxies,
            &self.manager.write_gate,
        )
        .await;
    }

    async fn order_mine(&self) {
        self.app
            .build_structure(NAME, TICK, SITE, MINE)
            .await
            .unwrap();
    }

    async fn advance(&self) {
        self.app
            .get_galaxy_details(NAME, TICK, SITE, None)
            .await
            .unwrap();
        let galaxies = self.app.galaxies().lock().await;
        assert!(galaxies[NAME].needs_persist());
        assert_eq!(galaxies[NAME].get_dirty_systems(), &HashSet::from([SITE]));
        assert_eq!(galaxies[NAME].systems()[&SITE].get_resources(), self.before);
    }

    async fn assert_reopened_mine(self) {
        {
            let galaxies = self.app.galaxies().lock().await;
            let galaxy = &galaxies[NAME];
            assert!(!galaxy.needs_persist());
            assert!(galaxy.get_dirty_systems().is_empty());
            assert_eq!(galaxy.systems()[&SITE].get_events().len(), 1);
        }
        drop(self.manager);
        drop(self.app);
        self.db.close().await;
        let db = Database::connect(&self.url).await.unwrap();
        let galaxy = db.load_galaxy(NAME).await.unwrap().unwrap();
        let system = &galaxy.systems()[&SITE];
        assert_eq!(
            system.get_events().len(),
            1,
            "queued Mine must survive reopen"
        );
        let event = &system.get_events()[0];
        assert_eq!(event.structure, Some(MINE));
        assert_eq!(event.action, EventCallback::Build);
        assert_eq!(event.completion, TICK + 100);
        assert_eq!(system.get_resources(), self.before - DEBIT);
        assert_eq!(system.get_current_tick(), TICK);
        assert_eq!(galaxy.get_tick(), TICK);
        db.close().await;
    }
}

async fn hold_pool(db: &Database) -> Vec<PoolConnection<Sqlite>> {
    let mut held = Vec::new();
    for _ in 0..db.pool().options().get_max_connections() {
        held.push(db.pool().acquire().await.unwrap());
    }
    held
}

fn assert_pending(future: Pin<&mut impl Future>) {
    assert!(
        future
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
}

#[sqlx::test(migrations = false)]
async fn same_tick_order_during_autosave(_pool: SqlitePoolOptions, options: SqliteConnectOptions) {
    timeout(Duration::from_secs(15), async {
        let f = Fixture::new(options).await;
        f.advance().await;

        // One poll runs the snapshot synchronously up to the exhausted pool.
        let held = hold_pool(&f.db).await;
        let mut older = Box::pin(f.batch(&f.db));
        assert_pending(older.as_mut());
        assert!(
            f.app.galaxies().try_lock().is_ok(),
            "background I/O must not hold the map"
        );
        f.order_mine().await;
        drop(held);
        older.await;

        let saved = f.db.load_galaxy(NAME).await.unwrap().unwrap();
        assert_eq!(saved.get_tick(), TICK);
        assert!(saved.systems()[&SITE].get_events().is_empty());
        assert_eq!(
            f.app.galaxies().lock().await[NAME].get_dirty_systems(),
            &HashSet::from([SITE]),
            "autosave must not acknowledge the Mine it didn't write"
        );
        f.manager.shutdown().await.unwrap();
        f.assert_reopened_mine().await;
    })
    .await
    .expect("autosave and final flush timed out");
}

#[sqlx::test(migrations = false)]
async fn sequential_order_after_autosave(_pool: SqlitePoolOptions, options: SqliteConnectOptions) {
    timeout(Duration::from_secs(15), async {
        let f = Fixture::new(options).await;
        f.advance().await;
        f.batch(&f.db).await;
        assert!(!f.app.galaxies().lock().await[NAME].needs_persist());
        f.order_mine().await;
        f.manager.shutdown().await.unwrap();
        f.assert_reopened_mine().await;
    })
    .await
    .expect("sequential saves timed out");
}

#[sqlx::test(migrations = false)]
async fn final_flush_waits_for_older_autosave(
    _pool: SqlitePoolOptions,
    options: SqliteConnectOptions,
) {
    timeout(Duration::from_secs(15), async {
        let f = Fixture::new(options).await;
        f.advance().await;

        // Separate pools for the same file ensure that holding the older writer
        // before its transaction cannot itself block the final writer.
        let older_db = Database::connect(&f.url).await.unwrap();
        let held_older = hold_pool(&older_db).await;
        let mut older = Box::pin(f.batch(&older_db));
        assert_pending(older.as_mut());
        f.order_mine().await;

        let mut held_final = hold_pool(&f.db).await;
        held_final.pop().unwrap().return_to_pool().await;
        let mut final_flush = Box::pin(f.manager.shutdown());
        assert_pending(final_flush.as_mut());
        assert!(
            f.app.galaxies().try_lock().is_err(),
            "final flush reached the write gate"
        );
        f.db.pool()
            .try_acquire()
            .expect("final flush must not take the only idle connection ahead of autosave")
            .return_to_pool()
            .await;

        drop(held_older);
        drop(held_final);
        let ((), final_result) = tokio::join!(older, final_flush);
        final_result.unwrap();
        older_db.close().await;
        f.assert_reopened_mine().await;
    })
    .await
    .expect("overlapping autosave and final flush timed out");
}

#[sqlx::test(migrations = false)]
async fn failed_autosave_can_retry(_pool: SqlitePoolOptions, options: SqliteConnectOptions) {
    timeout(Duration::from_secs(15), async {
        let f = Fixture::new(options).await;
        f.advance().await;
        f.order_mine().await;
        sqlx::query(
            "CREATE TRIGGER fail_event BEFORE INSERT ON events
             BEGIN SELECT RAISE(ABORT, 'injected failure'); END",
        )
        .execute(f.db.pool())
        .await
        .unwrap();

        f.batch(&f.db).await;
        assert!(f.app.galaxies().lock().await[NAME].needs_persist());
        let saved = f.db.load_galaxy(NAME).await.unwrap().unwrap();
        assert_eq!(
            saved.get_tick(),
            0,
            "failed transaction must not advance disk state"
        );
        assert_eq!(saved.systems()[&SITE].get_resources(), f.before);
        assert!(saved.systems()[&SITE].get_events().is_empty());

        sqlx::query("DROP TRIGGER fail_event")
            .execute(f.db.pool())
            .await
            .unwrap();
        f.batch(&f.db).await;
        f.assert_reopened_mine().await;
    })
    .await
    .expect("failed save and retry timed out");
}
