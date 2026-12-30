# Catalog and statistics plans

On a disposable PostgreSQL 18 / PostGIS 3.6 database with migrations applied, run seed.sql once and then plans.sql using psql with ON_ERROR_STOP. The fixture has 50,000 locations, 100 areas and 100 districts. plans.txt records the nine queries in script order with the default planner.

The address fragment uses GIN, distance and boundaries use GiST. Area and district filters use composite indexes. The common ACTIVE filter with a small first page reads the primary key. Ordering by district name across all points scans and sorts the joined rows. Recheck that cost on production-sized distributions. The fixture covers the present schema. Repeat against final catalog queries when stop, building, distance and peak-load projections exist.
