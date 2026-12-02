pub mod permissions;
pub mod user_events;

pub use permissions::{
    PERMISSIONS_EXCHANGE, PermissionConsumer, PermissionPublisher,
    SERVICE_TEMPLATE_PERMISSIONS_QUEUE,
};
pub use user_events::{
    SERVICE_TEMPLATE_USER_EVENTS_QUEUE, USER_EVENTS_TOPIC, UserEventConsumer,
    UserEventMessagingError, UserEventPublisher,
};
