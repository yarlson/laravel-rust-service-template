use laravel::db::AnyTransaction;

pub(crate) async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("posts", |table| {
            table.uuid("id").primary();
            table.string("title").length(256);
            table.text("content").nullable();
            table.boolean("published").default(false);
            table.string("author_id");
            table.timestamps();

            table.index("author_id");
        })
        .await
}
