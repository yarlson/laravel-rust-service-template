use laravel::prelude::*;

use crate::infrastructure::middleware::require_internal_audience;
use crate::modules::users::handlers;

pub fn register(route: &mut Router) {
    route.post("/users", handlers::store);
    route.get("/users/{user_id}", handlers::show);
    route.patch("/users/{user_id}", handlers::update);
    route.delete("/users/{user_id}", handlers::destroy);

    route.middleware(require_internal_audience).group(|route| {
        route.post("/internal/users/get-by-ids", handlers::get_by_ids);
    });
}
