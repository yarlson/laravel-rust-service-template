use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

#[model]
pub struct Post {
    pub id: Uuid,
    pub title: String,
    pub content: Option<String>,
    #[default]
    pub published: bool,
    pub author_id: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(Post)]
pub struct PostFactory;

impl PostFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Post> {
        create!(Post {
            title: fake.sentence(),
            content: Some(fake.paragraph()),
            author_id: Uuid::now_v7().to_string(),
        })
    }
}
