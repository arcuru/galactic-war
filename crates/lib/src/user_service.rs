/// User service that handles galaxy account management and system assignment
use crate::{
    Coords,
    auth::{AuthError, AuthService},
    db::{Database, PersistenceError},
    models::UserGalaxyAccount,
};

#[derive(Debug, thiserror::Error)]
pub enum UserServiceError {
    #[error("Authentication error: {0}")]
    Auth(#[from] AuthError),

    #[error("Database error: {0}")]
    Database(#[from] PersistenceError),

    #[error("Galaxy is full, no available coordinates for new system")]
    GalaxyFull,

    #[error("Account name already taken in this galaxy")]
    AccountNameTaken,

    #[error("User already has an account in this galaxy")]
    UserAlreadyInGalaxy,

    #[error("User does not have an account in this galaxy")]
    UserNotInGalaxy,
}

/// Service for managing users within galaxies
pub struct UserService {
    auth: AuthService,
    db: Database,
}

impl UserService {
    /// Create a new user service
    pub fn new(db: Database) -> Self {
        let auth = AuthService::new(db.clone());
        Self { auth, db }
    }

    /// Get the auth service reference
    pub fn auth(&self) -> &AuthService {
        &self.auth
    }

    /// Join a galaxy - create a galaxy account and assign a system
    pub async fn join_galaxy(
        &self,
        user_id: i64,
        galaxy_name: &str,
        account_name: &str,
        app_state: &crate::app::AppState,
    ) -> Result<(UserGalaxyAccount, Coords), UserServiceError> {
        let galaxies = app_state.galaxies().clone();
        let db = self.db.clone();
        let galaxy_name = galaxy_name.to_owned();
        let account_name = account_name.to_owned();

        // Keep commit and publication together even if the request is dropped.
        tokio::spawn(async move {
            // Serialize competing joins and take the map lock before acquiring a DB connection.
            let mut galaxies = galaxies.lock().await;
            if db
                .get_user_galaxy_account(user_id, &galaxy_name)
                .await?
                .is_some()
            {
                return Err(UserServiceError::UserAlreadyInGalaxy);
            }
            if !db
                .is_account_name_available(&galaxy_name, &account_name)
                .await?
            {
                return Err(UserServiceError::AccountNameTaken);
            }

            let galaxy =
                galaxies
                    .get_mut(&galaxy_name)
                    .ok_or_else(|| PersistenceError::GalaxyNotFound {
                        name: galaxy_name.clone(),
                    })?;
            let (coords, system) = galaxy
                .prepare_user_system(crate::tick())
                .ok_or(UserServiceError::GalaxyFull)?;

            let account = db
                .create_galaxy_account_with_system(
                    user_id,
                    &galaxy_name,
                    &account_name,
                    coords,
                    &system,
                )
                .await?;

            // Older save snapshots couldn't contain this site. It's already durable;
            // publish it without changing the dirty state of any other system.
            galaxy.systems_mut().insert(coords, system);
            Ok((UserGalaxyAccount::from(account), coords))
        })
        .await
        .map_err(|error| {
            log::error!("Galaxy join task failed: {error}");
            PersistenceError::from(sqlx::Error::WorkerCrashed)
        })?
    }

    /// Get user's galaxy account
    pub async fn get_user_galaxy_account(
        &self,
        user_id: i64,
        galaxy_name: &str,
    ) -> Result<Option<UserGalaxyAccount>, UserServiceError> {
        if let Some(account) = self
            .db
            .get_user_galaxy_account(user_id, galaxy_name)
            .await?
        {
            Ok(Some(UserGalaxyAccount::from(account)))
        } else {
            Ok(None)
        }
    }

    /// Get all user's galaxy accounts
    pub async fn get_user_galaxy_accounts(
        &self,
        user_id: i64,
    ) -> Result<Vec<UserGalaxyAccount>, UserServiceError> {
        let accounts = self.db.get_user_galaxy_accounts(user_id).await?;
        Ok(accounts.into_iter().map(UserGalaxyAccount::from).collect())
    }

    /// Get systems owned by a user in a galaxy
    pub async fn get_user_systems_coords(
        &self,
        user_galaxy_account_id: i64,
    ) -> Result<Vec<Coords>, UserServiceError> {
        let systems = self.db.get_user_systems(user_galaxy_account_id).await?;
        Ok(systems
            .into_iter()
            .map(|sys| (sys.x as usize, sys.y as usize).into())
            .collect())
    }

    /// Update user's last active time
    pub async fn update_user_activity(
        &self,
        user_id: i64,
        galaxy_name: &str,
    ) -> Result<(), UserServiceError> {
        self.db
            .update_user_galaxy_last_active(user_id, galaxy_name)
            .await?;
        Ok(())
    }

    /// Check if account name is available in a galaxy
    pub async fn is_account_name_available(
        &self,
        galaxy_name: &str,
        account_name: &str,
    ) -> Result<bool, UserServiceError> {
        let available = self
            .db
            .is_account_name_available(galaxy_name, account_name)
            .await?;
        Ok(available)
    }
}

#[cfg(test)]
mod tests {
    use super::{UserService, UserServiceError};
    use crate::{
        Coords, EventCallback, Resources, StructureType,
        app::AppState,
        config::{GalaxyConfig, GalaxySize},
        db::Database,
        persistence::PersistenceConfig,
    };

    const GALAXY: &str = "join_test";
    const SITE: Coords = Coords { x: 0, y: 0 };
    const MINE: StructureType = StructureType::AsteroidMine;

    async fn open_app(db: &Database) -> AppState {
        AppState::with_database(
            db.clone(),
            PersistenceConfig {
                // Keep the shared SQLite database without a background save task.
                enabled: false,
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    async fn join_fixture(db: &Database, max_x: usize) -> AppState {
        let app = open_app(db).await;
        let mut rules: GalaxyConfig =
            serde_yaml::from_str(include_str!("../../bin/galaxies/blitz.yaml")).unwrap();
        rules.system_count = 0;
        rules.size = GalaxySize { x: max_x, y: 0 };
        app.create_galaxy(GALAXY, &rules, 0).await.unwrap();
        app
    }

    async fn fixture_user(db: &Database, name: &str) -> i64 {
        db.create_user(name, &format!("{name}@example.invalid"), "fixture")
            .await
            .unwrap()
    }

    async fn setup(galaxy_names: &[&str]) -> (AppState, UserService) {
        let db = Database::new_test().await.unwrap();
        let app_state = open_app(&db).await;
        let config = GalaxyConfig {
            size: GalaxySize { x: 10, y: 10 },
            ..Default::default()
        };
        for name in galaxy_names {
            app_state.create_galaxy(name, &config, 0).await.unwrap();
        }
        (app_state, UserService::new(db))
    }

    #[tokio::test]
    async fn competing_joins_leave_full_galaxy_retryable() {
        let db = Database::new_test().await.unwrap();
        let app = join_fixture(&db, 0).await;
        let users = UserService::new(db.clone());
        let a = fixture_user(&db, "alpha").await;
        let b = fixture_user(&db, "beta").await;

        let (first, second) = tokio::join!(
            users.join_galaxy(a, GALAXY, "alpha", &app),
            users.join_galaxy(b, GALAXY, "beta", &app),
        );
        let ((winner, coords), loser_id, loser_name) = match (first, second) {
            (Ok(joined), Err(UserServiceError::GalaxyFull)) => (joined, b, "beta"),
            (Err(UserServiceError::GalaxyFull), Ok(joined)) => (joined, a, "alpha"),
            results => panic!("expected one success and one full galaxy: {results:?}"),
        };
        assert_eq!(coords, SITE);
        assert!(matches!(
            users.join_galaxy(loser_id, GALAXY, loser_name, &app).await,
            Err(UserServiceError::GalaxyFull)
        ));
        assert!(
            users
                .get_user_galaxy_accounts(loser_id)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            users
                .is_account_name_available(GALAXY, loser_name)
                .await
                .unwrap()
        );
        assert_eq!(app.galaxies().lock().await[GALAXY].systems().len(), 1);
        assert_eq!(
            users.get_user_systems_coords(winner.id).await.unwrap(),
            [SITE]
        );
        assert_eq!(db.get_systems(GALAXY).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn failed_join_rolls_back_and_reuses_site_and_name() {
        let db = Database::new_test().await.unwrap();
        let app = join_fixture(&db, 1).await;
        let users = UserService::new(db.clone());
        let incumbent = fixture_user(&db, "incumbent").await;
        let newcomer = fixture_user(&db, "newcomer").await;
        let (incumbent, home) = users
            .join_galaxy(incumbent, GALAXY, "home", &app)
            .await
            .unwrap();
        let tick = app.galaxies().lock().await[GALAXY].systems()[&home].get_current_tick();
        let pending = app.build_structure(GALAXY, tick, home, MINE).await.unwrap();
        let home_id = db.get_systems(GALAXY).await.unwrap()[0].id;

        sqlx::query(
            "CREATE TRIGGER reject_starting_structure BEFORE INSERT ON structures
             WHEN NEW.structure_type = 'storagedepot'
             BEGIN SELECT RAISE(ABORT, 'test rejection of starting structure'); END",
        )
        .execute(db.pool())
        .await
        .unwrap();
        let result = users.join_galaxy(newcomer, GALAXY, "retry", &app).await;
        assert!(
            matches!(&result, Err(UserServiceError::Database(error))
                if error.to_string().contains("test rejection of starting structure")),
            "unexpected join result: {result:?}"
        );
        assert!(
            users
                .get_user_galaxy_accounts(newcomer)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            users
                .is_account_name_available(GALAXY, "retry")
                .await
                .unwrap()
        );
        let rows = db.get_systems(GALAXY).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, home_id);
        assert_eq!(rows[0].user_galaxy_account_id, Some(incumbent.id));
        let structures: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM structures")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(structures, 5);
        assert!(db.get_events(home_id).await.unwrap().is_empty());
        {
            let galaxies = app.galaxies().lock().await;
            let galaxy = &galaxies[GALAXY];
            assert_eq!(galaxy.systems().len(), 1);
            assert_eq!(
                galaxy
                    .get_dirty_systems()
                    .iter()
                    .copied()
                    .collect::<Vec<_>>(),
                [home]
            );
        }

        sqlx::query("DROP TRIGGER reject_starting_structure")
            .execute(db.pool())
            .await
            .unwrap();
        let (joined, coords) = users
            .join_galaxy(newcomer, GALAXY, "retry", &app)
            .await
            .unwrap();
        assert_ne!(coords, home);
        assert!(
            db.get_events(home_id).await.unwrap().is_empty(),
            "join flushed unrelated work"
        );
        assert_eq!(app.save_all().await.unwrap(), 1);
        let events = db.get_events(home_id).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].completion_tick as usize, pending.completion);
        assert_eq!(
            users.get_user_systems_coords(incumbent.id).await.unwrap(),
            [home]
        );
        assert_eq!(
            users.get_user_systems_coords(joined.id).await.unwrap(),
            [coords]
        );
    }

    // Drop the app without any save and reconnect to a disposable SQLite file.
    #[sqlx::test(migrations = false)]
    async fn joined_colony_is_playable_on_immediate_reopen(
        _pool_options: sqlx::sqlite::SqlitePoolOptions,
        options: sqlx::sqlite::SqliteConnectOptions,
    ) {
        let url = format!("sqlite:{}", options.get_filename().display());
        let db = Database::connect(&url).await.unwrap();
        let app = join_fixture(&db, 0).await;
        let users = UserService::new(db.clone());
        let id = fixture_user(&db, "pilot").await;
        let (account, coords) = users.join_galaxy(id, GALAXY, "pilot", &app).await.unwrap();
        assert_eq!(coords, SITE);
        let tick = app.galaxies().lock().await[GALAXY].systems()[&SITE].get_current_tick();
        drop(users);
        drop(app);
        db.close().await;

        let db = Database::connect(&url).await.unwrap();
        let app = open_app(&db).await;
        let users = UserService::new(db.clone());
        assert_eq!(
            users
                .get_user_galaxy_account(id, GALAXY)
                .await
                .unwrap()
                .unwrap()
                .id,
            account.id
        );
        assert_eq!(
            users.get_user_systems_coords(account.id).await.unwrap(),
            [SITE]
        );
        {
            let galaxies = app.galaxies().lock().await;
            let system = &galaxies[GALAXY].systems()[&SITE];
            assert_eq!(system.get_current_tick(), tick);
            assert_eq!(
                system.get_resources(),
                Resources {
                    metal: 225,
                    crew: 200,
                    water: 250
                }
            );
            assert_eq!(
                system
                    .get_structures()
                    .into_iter()
                    .collect::<std::collections::HashMap<_, _>>(),
                [
                    (StructureType::Colony, 1),
                    (StructureType::Hatchery, 0),
                    (MINE, 0),
                    (StructureType::WaterHarvester, 0),
                    (StructureType::StorageDepot, 0),
                ]
                .into_iter()
                .collect()
            );
        }
        let order = app.build_structure(GALAXY, tick, SITE, MINE).await.unwrap();
        assert_eq!(order.action, EventCallback::Build);
        assert_eq!(order.structure, Some(MINE));
        assert_eq!(order.completion, tick + 100);
        drop(users);
        drop(app);
        db.close().await;
    }

    #[tokio::test]
    async fn test_join_galaxy() {
        let galaxy_name = "test_galaxy";
        let (app_state, user_service) = setup(&[galaxy_name]).await;
        let user = user_service
            .auth()
            .register_user("testuser", "test@example.invalid", "test-only")
            .await
            .expect("Failed to register user");

        let account_name = "TestAccount";
        let (account, coords) = user_service
            .join_galaxy(user.id, galaxy_name, account_name, &app_state)
            .await
            .expect("Failed to join galaxy");

        assert_eq!(account.user_id, user.id);
        assert_eq!(account.galaxy_name, galaxy_name);
        assert_eq!(account.account_name, account_name);

        assert!(
            app_state.galaxies().lock().await[galaxy_name]
                .systems()
                .contains_key(&coords)
        );
        assert_eq!(
            user_service
                .get_user_systems_coords(account.id)
                .await
                .unwrap(),
            vec![coords]
        );

        let duplicate_result = user_service
            .join_galaxy(user.id, galaxy_name, "AnotherName", &app_state)
            .await;
        assert!(
            matches!(duplicate_result, Err(UserServiceError::UserAlreadyInGalaxy)),
            "unexpected rejoin result: {duplicate_result:?}"
        );

        let user2 = user_service
            .auth()
            .register_user("testuser2", "test2@example.invalid", "test-only")
            .await
            .expect("Failed to register user2");

        let name_taken_result = user_service
            .join_galaxy(user2.id, galaxy_name, account_name, &app_state)
            .await;
        assert!(
            matches!(name_taken_result, Err(UserServiceError::AccountNameTaken)),
            "unexpected name collision result: {name_taken_result:?}"
        );
    }

    #[tokio::test]
    async fn test_user_galaxy_accounts() {
        let galaxy1 = "galaxy1";
        let galaxy2 = "galaxy2";
        let (app_state, user_service) = setup(&[galaxy1, galaxy2]).await;
        let user = user_service
            .auth()
            .register_user("multiuser", "multi@example.invalid", "test-only")
            .await
            .expect("Failed to register user");

        let account_name = "TestAccount";
        let (account1, _) = user_service
            .join_galaxy(user.id, galaxy1, account_name, &app_state)
            .await
            .expect("Failed to join galaxy1");
        let (account2, _) = user_service
            .join_galaxy(user.id, galaxy2, account_name, &app_state)
            .await
            .expect("Failed to join galaxy2");
        assert_ne!(account1.id, account2.id);

        let accounts = user_service
            .get_user_galaxy_accounts(user.id)
            .await
            .expect("Failed to get user galaxy accounts");

        assert_eq!(accounts.len(), 2);
        for (galaxy_name, account_id) in [(galaxy1, account1.id), (galaxy2, account2.id)] {
            assert!(accounts.iter().any(|a| a.id == account_id));

            let account = user_service
                .get_user_galaxy_account(user.id, galaxy_name)
                .await
                .expect("Failed to get specific account")
                .expect("Account should exist");

            assert_eq!(account.id, account_id);
            assert_eq!(account.galaxy_name, galaxy_name);
            assert_eq!(account.account_name, account_name);
        }
    }
}
