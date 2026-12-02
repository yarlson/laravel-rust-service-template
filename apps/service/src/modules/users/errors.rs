use laravel::errors::Status;

#[derive(Debug, thiserror::Error, Status)]
#[error("User not found")]
#[status(404)]
pub struct UserNotFoundError {
    pub id: String,
}

impl UserNotFoundError {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}
