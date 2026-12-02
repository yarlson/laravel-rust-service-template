use std::sync::Arc;

use laravel::container::{Inject, singleton};
use laravel::model::{create, update};
use laravel::str::Uuid;
use service_api_contracts::{CreateUserRequestBody, UpdateUserRequestBody};

use crate::modules::users::{User, UserLoader, UserNotFoundError};

pub struct UserService {
    loader: Arc<UserLoader>,
}

#[singleton]
async fn user_service(loader: Inject<UserLoader>) -> laravel::Result<UserService> {
    Ok(UserService::new(loader.into()))
}

impl UserService {
    #[must_use]
    pub fn new(loader: Arc<UserLoader>) -> Self {
        Self { loader }
    }

    /// Creates a new user record and invalidates any stale cache entry.
    ///
    /// # Errors
    ///
    /// Returns an error if inserting the user into the database fails (e.g. duplicate email).
    pub async fn create_user(&self, input: CreateUserRequestBody) -> laravel::Result<User> {
        let user = create!(User {
            name: input.name,
            age: input.age,
            email: input.email,
            internal_note: input.internal_note,
        })
        .await?;

        self.loader.invalidate(&user.id.to_string()).await;

        tracing::info!(user.id = %user.id, "Created user");

        Ok(user)
    }

    /// Resolves a user by ID, returning [`UserNotFoundError`] if no matching record exists.
    ///
    /// # Errors
    ///
    /// Returns [`UserNotFoundError`] when not found, or a database error on query failure.
    pub async fn get_user(&self, user_id: &str) -> laravel::Result<User> {
        let user =
            self.find_user_by_id(user_id).await?.ok_or_else(|| UserNotFoundError::new(user_id))?;

        tracing::debug!(user.id = %user.id, "Resolved user");

        Ok(user)
    }

    /// Looks up a user by ID across L1/L2 caches and the backing database.
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails.
    pub async fn find_user_by_id(&self, user_id: &str) -> laravel::Result<Option<User>> {
        if let Some(user) = self.loader.get_in_memory_only(user_id).await {
            return Ok(Some(user));
        }

        self.loader.get(user_id).await
    }

    /// Fetches all users matching any valid UUID in `user_ids`.
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails.
    pub async fn get_users(&self, user_ids: &[String]) -> laravel::Result<Vec<User>> {
        let uuids: Vec<Uuid> = user_ids.iter().filter_map(|id| Uuid::parse_str(id).ok()).collect();

        if uuids.is_empty() {
            return Ok(Vec::new());
        }

        let users = User::query().filter(User::id.is_in(uuids)).get().await?;

        tracing::debug!(count = users.len(), "Resolved users");

        Ok(users)
    }

    /// Applies partial updates to an existing user in a single query and invalidates cache.
    ///
    /// # Errors
    ///
    /// Returns an error if looking up or updating the user record fails.
    pub async fn update_user(
        &self,
        user_id: &str,
        input: UpdateUserRequestBody,
    ) -> laravel::Result<()> {
        let Ok(uuid) = Uuid::parse_str(user_id) else {
            return Ok(());
        };

        let Some(mut user) = User::find(uuid).await? else {
            return Ok(());
        };

        match (input.name, input.email) {
            (Some(name), Some(email)) => {
                update!(user { name, email }).await?;
            }
            (Some(name), None) => {
                update!(user { name }).await?;
            }
            (None, Some(email)) => {
                update!(user { email }).await?;
            }
            (None, None) => return Ok(()),
        }

        self.loader.invalidate(user_id).await;

        tracing::info!(user.id = user_id, "Updated user");

        Ok(())
    }

    /// Deletes a user by ID (if valid) and invalidates cached entries.
    ///
    /// # Errors
    ///
    /// Returns an error if the database delete fails.
    pub async fn delete_user(&self, user_id: &str) -> laravel::Result<()> {
        if let Ok(uuid) = Uuid::parse_str(user_id) {
            User::query().filter(User::id.eq(uuid)).delete().await?;
        }

        self.loader.invalidate(user_id).await;

        tracing::info!(user.id = user_id, "Deleted user");

        Ok(())
    }
}
