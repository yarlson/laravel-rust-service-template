use aws_config::BehaviorVersion;
use aws_sdk_sns::Client as SnsClient;
use aws_sdk_sqs::Client as SqsClient;

use crate::config::AwsConfig;

pub async fn build_aws_clients(config: &AwsConfig) -> (SnsClient, SqsClient) {
    let mut loader = aws_config::defaults(BehaviorVersion::latest())
        .region(aws_config::Region::new(config.region.clone()));

    if let (Some(access_key), Some(secret_key)) = (
        config.access_key_id.as_deref().filter(|s| !s.is_empty()),
        config.secret_access_key.as_deref().filter(|s| !s.is_empty()),
    ) {
        loader = loader.credentials_provider(aws_sdk_sqs::config::Credentials::new(
            access_key,
            secret_key,
            None,
            None,
            "laravel-rust-static",
        ));
    }

    if let Some(endpoint) = config.endpoint.as_deref().filter(|s| !s.is_empty()) {
        loader = loader.endpoint_url(endpoint);
    }

    let sdk_config = loader.load().await;
    (SnsClient::new(&sdk_config), SqsClient::new(&sdk_config))
}
