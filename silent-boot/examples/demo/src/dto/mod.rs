//! 入参和出参（DTO）：入参做校验，出参只暴露该给前端的字段。这里不出现实体类型。

pub mod article;

// `generate module` 生成的模块登记在这个区块里。
// <silent-boot:gen:mods>
pub mod category;
pub mod customer;
pub mod order_item;
pub mod product;
pub mod review;
pub mod shipment;
pub mod supplier;
pub mod tag;
pub mod warehouse;
// </silent-boot:gen:mods>
