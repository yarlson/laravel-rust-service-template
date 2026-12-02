use std::sync::Arc;

use app::infrastructure::{AmplitudeClient, AmplitudeEvent, FakeAmplitude};
use laravel::testing::prelude::*;

#[laravel::test]
async fn container_services_can_be_swapped_for_fakes_in_tests(
    app: Application,
) -> laravel::Result<()> {
    let fake = Arc::new(FakeAmplitude::default());
    app.swap_as(Arc::clone(&fake) as Arc<dyn AmplitudeClient>);

    let resolved = app.resolve::<dyn AmplitudeClient>().await;
    resolved
        .track(AmplitudeEvent {
            event_type: "user.created".to_owned(),
            user_id: Some("user-1".to_owned()),
            event_properties: json!({ "source": "test" }),
        })
        .await?;

    let recorded = fake.recorded_events();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].event_type, "user.created");

    Ok(())
}
