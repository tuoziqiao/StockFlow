CREATE TABLE spec_templates (
 id INTEGER PRIMARY KEY,
 specification TEXT NOT NULL CHECK(length(specification) BETWEEN 1 AND 100),
 unit TEXT NOT NULL CHECK(length(unit) BETWEEN 1 AND 20),
 is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0,1)),
 UNIQUE(specification,unit)
) STRICT;
INSERT INTO spec_templates(specification,unit)
 SELECT DISTINCT specification,unit FROM product_skus WHERE specification<>'' AND is_active;

