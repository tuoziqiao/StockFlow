CREATE TABLE products (
 id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 9007199254740991),
 name TEXT NOT NULL UNIQUE CHECK(length(name) BETWEEN 1 AND 100),
 is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0,1)),
 created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE product_skus (
 id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 9007199254740991),
 product_id INTEGER NOT NULL REFERENCES products(id),
 specification TEXT NOT NULL DEFAULT '' CHECK(length(specification)<=100),
 unit TEXT NOT NULL CHECK(length(unit) BETWEEN 1 AND 20),
 remark TEXT NOT NULL DEFAULT '' CHECK(length(remark)<=500),
 is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0,1)),
 created_at TEXT NOT NULL,
 updated_at TEXT NOT NULL,
 UNIQUE(product_id,specification)
) STRICT;

CREATE TABLE inventory_balances (
 sku_id INTEGER PRIMARY KEY REFERENCES product_skus(id),
 opening_stock INTEGER NOT NULL DEFAULT 0 CHECK(opening_stock BETWEEN 0 AND 9007199254740991),
 total_in INTEGER NOT NULL DEFAULT 0 CHECK(total_in BETWEEN 0 AND 9007199254740991),
 total_out INTEGER NOT NULL DEFAULT 0 CHECK(total_out BETWEEN 0 AND 9007199254740991),
 current_stock INTEGER NOT NULL DEFAULT 0 CHECK(current_stock BETWEEN 0 AND 9007199254740991),
 updated_at TEXT NOT NULL,
 CHECK(current_stock = opening_stock + total_in - total_out)
) STRICT;

CREATE TABLE import_batches (
 id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 9007199254740991),
 kind TEXT NOT NULL CHECK(kind IN ('opening','transactions')),
 file_sha256 TEXT NOT NULL,
 actor_id INTEGER NOT NULL REFERENCES users(id),
 row_count INTEGER NOT NULL CHECK(row_count>0),
 created_at TEXT NOT NULL,
 UNIQUE(kind,file_sha256)
) STRICT;

CREATE TABLE inventory_transactions (
 id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 9007199254740991),
 sku_id INTEGER NOT NULL REFERENCES product_skus(id),
 business_date TEXT NOT NULL,
 type TEXT NOT NULL CHECK(type IN ('IN','OUT')),
 quantity INTEGER NOT NULL CHECK(quantity BETWEEN 1 AND 1000000000),
 product_name_snapshot TEXT NOT NULL,
 specification_snapshot TEXT NOT NULL DEFAULT '',
 unit_snapshot TEXT NOT NULL,
 counterparty TEXT NOT NULL DEFAULT '' CHECK(length(counterparty)<=200),
 handler_name TEXT NOT NULL DEFAULT '' CHECK(length(handler_name)<=100),
 remark TEXT NOT NULL DEFAULT '' CHECK(length(remark)<=500),
 actor_id INTEGER NOT NULL REFERENCES users(id),
 balance_after INTEGER NOT NULL CHECK(balance_after BETWEEN 0 AND 9007199254740991),
 reverses_id INTEGER UNIQUE REFERENCES inventory_transactions(id),
 reversal_reason TEXT,
 import_batch_id INTEGER REFERENCES import_batches(id),
 import_row INTEGER,
 created_at TEXT NOT NULL,
 CHECK(reverses_id IS NULL OR reverses_id<>id),
 CHECK((reverses_id IS NULL AND reversal_reason IS NULL) OR
       (reverses_id IS NOT NULL AND length(trim(reversal_reason)) BETWEEN 1 AND 500
        AND reversal_reason IS NOT NULL)),
 CHECK((import_batch_id IS NULL AND import_row IS NULL) OR
       (import_batch_id IS NOT NULL AND import_row IS NOT NULL AND import_row>0)),
 UNIQUE(import_batch_id,import_row)
) STRICT;
CREATE INDEX ix_tx_sku_date ON inventory_transactions(sku_id,business_date DESC,id DESC);
CREATE INDEX ix_tx_date ON inventory_transactions(business_date DESC,id DESC);
CREATE INDEX ix_tx_type_date ON inventory_transactions(type,business_date DESC,id DESC);
CREATE INDEX ix_tx_actor ON inventory_transactions(actor_id);

CREATE TABLE idempotency_keys (
 actor_id INTEGER NOT NULL REFERENCES users(id),
 scope TEXT NOT NULL,
 request_key TEXT NOT NULL,
 payload_sha256 TEXT NOT NULL,
 status_code INTEGER NOT NULL,
 response_json TEXT NOT NULL,
 created_at TEXT NOT NULL,
 PRIMARY KEY(actor_id,scope,request_key)
) STRICT;

-- 强化不可变约束：流水成功后只追加、不物理删除。
CREATE TRIGGER tx_no_update BEFORE UPDATE ON inventory_transactions
BEGIN SELECT RAISE(ABORT,'inventory transaction is immutable'); END;
CREATE TRIGGER tx_no_delete BEFORE DELETE ON inventory_transactions
BEGIN SELECT RAISE(ABORT,'inventory transaction is immutable'); END;

CREATE VIEW ledger AS
SELECT s.id,s.product_id,p.name AS product_name,s.specification,s.unit,s.remark,
       s.is_active AND p.is_active AS is_active,b.opening_stock,b.total_in,b.total_out,b.current_stock,
       EXISTS(SELECT 1 FROM inventory_transactions t WHERE t.sku_id=s.id) AS locked
FROM product_skus s JOIN products p ON p.id=s.product_id
JOIN inventory_balances b ON b.sku_id=s.id;

CREATE VIEW balance_errors AS
WITH totals AS (
 SELECT sku_id,sum(CASE WHEN type='IN' THEN quantity ELSE 0 END) AS incoming,
 sum(CASE WHEN type='OUT' THEN quantity ELSE 0 END) AS outgoing
 FROM inventory_transactions GROUP BY sku_id
)
SELECT s.id FROM product_skus s LEFT JOIN inventory_balances b ON b.sku_id=s.id
LEFT JOIN totals t ON t.sku_id=s.id
WHERE b.sku_id IS NULL OR b.total_in<>coalesce(incoming,0) OR b.total_out<>coalesce(outgoing,0)
 OR b.current_stock<>b.opening_stock+coalesce(incoming,0)-coalesce(outgoing,0);

CREATE TRIGGER opening_lock BEFORE UPDATE OF opening_stock ON inventory_balances
WHEN EXISTS(SELECT 1 FROM inventory_transactions WHERE sku_id=OLD.sku_id)
BEGIN SELECT RAISE(ABORT,'opening locked'); END;
CREATE TRIGGER sku_lock BEFORE UPDATE OF product_id,specification,unit ON product_skus
WHEN (NEW.product_id<>OLD.product_id OR NEW.specification<>OLD.specification OR NEW.unit<>OLD.unit)
 AND EXISTS(SELECT 1 FROM inventory_transactions WHERE sku_id=OLD.id)
BEGIN SELECT RAISE(ABORT,'sku locked'); END;
CREATE TRIGGER product_lock BEFORE UPDATE OF name ON products
WHEN NEW.name<>OLD.name AND EXISTS(SELECT 1 FROM ledger WHERE product_id=OLD.id AND locked)
BEGIN SELECT RAISE(ABORT,'product locked'); END;
