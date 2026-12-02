use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

use laravel::container::singleton;

/// Sample in-memory permissions store used by `PermissionConsumer` (mirrors `PermissionsService.ts`).
#[derive(Default)]
pub struct PermissionsService {
    store: RwLock<HashMap<String, Vec<String>>>,
}

#[singleton]
async fn permissions_service() -> laravel::Result<PermissionsService> {
    Ok(PermissionsService::default())
}

impl PermissionsService {
    pub fn set_permissions(&self, user_id: impl Into<String>, permissions: Vec<String>) {
        let mut guard = self.store.write().unwrap_or_else(PoisonError::into_inner);
        guard.insert(user_id.into(), permissions);
    }

    #[must_use]
    pub fn get_user_permissions_bulk(&self, user_ids: &[String]) -> HashMap<String, Vec<String>> {
        let guard = self.store.read().unwrap_or_else(PoisonError::into_inner);
        user_ids
            .iter()
            .filter_map(|id| guard.get(id).map(|perms| (id.clone(), perms.clone())))
            .collect()
    }

    pub fn delete_all(&self) {
        let mut guard = self.store.write().unwrap_or_else(PoisonError::into_inner);
        guard.clear();
    }
}
