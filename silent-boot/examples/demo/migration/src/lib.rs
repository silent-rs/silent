//! 应用的迁移器。
//!
//! - 新增迁移：`cargo run -- migrate generate "create order"`，会生成文件并登记到下面两个受管区块；
//! - 执行迁移：`cargo run -- migrate up`；查看状态：`cargo run -- migrate status`；
//! - 框架自己的迁移由 silent-boot 负责，记录在 `sb_migrations`，和应用迁移互不影响。

use silent_boot::db::migrate::*;

#[derive(Debug, Default, Clone, Copy)]
pub struct Migrator;

impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            // <silent-boot:gen:list>
            Box::new(m20261126_000001_create_article::Migration),
            Box::new(m20261210_134257_create_product::Migration),
            Box::new(m20261210_134635_create_category::Migration),
            Box::new(m20261210_134645_create_tag::Migration),
            Box::new(m20261210_134649_create_order_item::Migration),
            Box::new(m20261210_134653_create_customer::Migration),
            Box::new(m20261210_134657_create_supplier::Migration),
            Box::new(m20261210_134701_create_warehouse::Migration),
            Box::new(m20261210_134705_create_shipment::Migration),
            Box::new(m20261210_134710_create_review::Migration),
            // </silent-boot:gen:list>
        ]
    }
}

// <silent-boot:gen:mods>
pub mod m20261126_000001_create_article;
pub mod m20261210_134257_create_product;
pub mod m20261210_134635_create_category;
pub mod m20261210_134645_create_tag;
pub mod m20261210_134649_create_order_item;
pub mod m20261210_134653_create_customer;
pub mod m20261210_134657_create_supplier;
pub mod m20261210_134701_create_warehouse;
pub mod m20261210_134705_create_shipment;
pub mod m20261210_134710_create_review;
// </silent-boot:gen:mods>
