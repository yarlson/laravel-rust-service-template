use laravel::db::AnyTransaction;

pub(crate) async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.uuid("id").primary();
            table.integer("age").nullable();
            table.string("email").unique();
            table.string("name");
            table.string("internal_note");

            table.index("name");
        })
        .await?;

    // Deliberately no foreign key constraint on user_id (matching node-service-template).
    tx.schema()
        .create("profiles", |table| {
            table.uuid("id").primary();
            table.string("bio").nullable();
            table.integer("age").nullable();
            table.string("email").unique();
            table.uuid("user_id").unique();

            table.index("user_id");
        })
        .await
}
