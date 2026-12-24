# P2 产品与库存

本阶段只实现后端业务和自测代码。按用户要求未编译、未运行迁移和测试，以下结果均为验收预期。没有新增依赖。正式界面和冲销按 P3 实施，Excel 按 P4 实施。

## 接口

统一前缀 `/api/v1`。沿用 P1 登录 Cookie，写请求需要同源 Origin、JSON 和来自 `GET /auth/me` 的 `X-CSRF-Token`。示例 ID 请替换为前一步返回的 data.id。请使用隔离测试库。

|方法和路径|权限|请求示例或说明|
|---|---|---|
|POST /products|product.manage|投递 `{"name":"电机"}`|
|POST /products/1/skus|product.manage|投递 `{"specification":"美规","unit":"个","opening_stock":10}`。显式设置期初另需 inventory.opening。省略期初默认为零。|
|PATCH /products/1、PATCH /skus/1|product.manage|例如 `{"is_active":false}`。产品须先停用全部 SKU，SKU 须无库存。已有流水后锁定名称、规格和单位，备注仍可更新。|
|PUT /skus/1/opening|inventory.opening|投递 `{"opening_stock":10}`。仅允许无流水的启用 SKU。|
|GET /products、GET /products/1/skus|product.read|产品及登记候选，可传 is_active=true。|
|GET /inventory、GET /inventory/1|inventory.read|例 `/inventory?q=电机&sort=current_stock&order=desc&page=1&page_size=20`。|
|POST /transactions|transaction.in 或 transaction.out|按 IN 或 OUT 判断权限，另需 Idempotency-Key。|
|GET /transactions、GET /transactions/1|transaction.read|例 `/transactions?sku_id=1&type=OUT&from=2026-12-01&to=2026-12-31`。可按 quantity、counterparty、handler_name 过滤。|

列表默认 20 条，最多 100 条。业务日期按当前配置限定的上海时区当天校验，不能是未来日期。手工登记示例：

```json
{
  "business_date": "2020-02-29",
  "type": "OUT",
  "sku_id": 1,
  "quantity": 8,
  "counterparty": "测试客户",
  "handler_name": "测试经办人",
  "remark": ""
}
```

为每次新登记生成一个 UUID，写入请求头 `Idempotency-Key`。网络超时重试时保留原键、原内容和账号。预期首次与重放均返回 201，余额快照为 2。相同键改数量返回 409。新键再次出库 8 应返回 409 和 `error.details.available=2`。实际最新余额请重新查询台账。

## 迁移与对账

[0004_inventory.sql](../backend/migrations/0004_inventory.sql) 追加产品、规格、余额、不可变流水、幂等记录与导入批次关联结构。P1 已有迁移保持不变。启动时沿用旧库快照机制。升级前仍请停服并保留完整数据副本。新打包目录为 release/p2，直接运行不会读取 release/p1 的数据。

启动和台账查询核对全库，登记和期初变更检查相关 SKU。对账异常时不自动修改余额。请保留现场、备份后检查 `SELECT * FROM balance_errors`，正常应为零行。全量汇总的性能尚未测量。

## 自测

先按 [README](../README.md) 生成 frontend/dist。在根目录执行：

```powershell
cargo test --manifest-path backend/Cargo.toml --locked p1_tests::p2 -- --nocapture
```

[测试代码](../backend/src/p1_tests/p2.rs) 使用临时磁盘 SQLite 和 Axum 路由。重点核对以下预期。

- P1 迁移到 P2 后保留元数据，初始台账无样例。并发同键入库只增加一次，24 变 26。
- 50 个不同键请求分别出库 8，初始 10 时仅一次成功。故意令审计写入失败后，余额、流水和幂等记录不增加。
- 4 个产品、9 个 SKU、13 条历史流水，逐行比较并汇总 211 + 45 − 34 = 222。历史流水用测试 SQL 构造，保留四条空经办人，不证明 Excel 导入通过。
- 还需人工复核只读账号权限、跨客户端并发、日期边界、旧库恢复和大数据量性能。浏览器冒烟脚本仍覆盖 P1 页面，不能替代库存 API 验收。
