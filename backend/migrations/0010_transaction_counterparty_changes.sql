CREATE TABLE transaction_counterparty_changes (
 id INTEGER PRIMARY KEY,
 transaction_id INTEGER NOT NULL REFERENCES inventory_transactions(id),
 old_name TEXT NOT NULL CHECK(length(old_name)<=200),
 new_name TEXT NOT NULL CHECK(length(new_name)<=200 AND new_name<>old_name),
 reason TEXT NOT NULL CHECK(length(reason)<=500),
 actor_id INTEGER NOT NULL REFERENCES users(id),
 actor_name TEXT NOT NULL,
 created_at TEXT NOT NULL
) STRICT;
CREATE INDEX ix_counterparty_changes ON transaction_counterparty_changes(transaction_id,id DESC);
CREATE TRIGGER counterparty_change_no_update BEFORE UPDATE ON transaction_counterparty_changes
BEGIN SELECT RAISE(ABORT,'immutable counterparty change'); END;
CREATE TRIGGER counterparty_change_no_delete BEFORE DELETE ON transaction_counterparty_changes
BEGIN SELECT RAISE(ABORT,'immutable counterparty change'); END;

CREATE VIEW current_transactions AS
SELECT t.id,t.sku_id,s.product_id,t.business_date,t.type,t.quantity,
       t.product_name_snapshot AS product_name,t.specification_snapshot AS specification,
       t.unit_snapshot AS unit,coalesce(c.new_name,t.counterparty) AS counterparty,
       t.handler_name,t.remark,t.actor_id,t.balance_after,t.created_at,t.reverses_id,
       rev.id AS reversed_by,t.reversal_reason,coalesce(c.id,0) AS change_id
FROM inventory_transactions t
JOIN product_skus s ON s.id=t.sku_id
LEFT JOIN inventory_transactions rev ON rev.reverses_id=t.id
LEFT JOIN transaction_counterparty_changes c ON c.id=(
 SELECT id FROM transaction_counterparty_changes WHERE transaction_id=t.id ORDER BY id DESC LIMIT 1
);
