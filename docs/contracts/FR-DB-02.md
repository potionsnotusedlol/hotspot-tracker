# FR-DB-02. Версионирование схемы Flyway и первый набор Wi-Fi

[Задача #95](https://github.com/potionsnotusedlol/hotspot-tracker/issues/95) · [Среда FR-DB-01](https://github.com/potionsnotusedlol/hotspot-tracker/issues/94) · [OpenAPI](../openapi.yaml)

## Границы и последовательность

Предложение для согласования с владельцами каталога и импорта. Первый набор — ACCESS_POINTS. Миграции остальных наборов, связок, нагрузки и статистики последуют отдельно. Правила применения версий общие.

1. В [db/migration](../../server/src/main/resources/db/migration/) сохраняются существующие версии app_user, refresh_token и report_job. Для каждого изменения добавляется новый файл `VYYYYMMDDHHMM__description.sql` с уникальной версией выше последней в целевой ветке. Перед слиянием сверить порядок с master. Опубликованные применённые файлы неизменяемы.
2. Миграции выполняет роль Flyway в public после подготовки расширений. Все прикладные таблицы создаёт мигратор, чтобы действовали его настройки выдачи прав. Приложение работает с данными без DDL.
3. Порядок первой группы — admin_okrug, district, wifi_access_point. Независимая группа — import_job после app_user, затем import_rejection и wifi_access_point_stage. Внешние ключи добавляются после создания их целей. Каждую таблицу создаёт одна миграция. FR-IMP-04 и FR-IMP-12 используют эти объекты.
4. Ограничения целостности входят в миграции таблиц. Пространственные индексы, индексы фильтров и поиска выделены в FR-DB-03–05.

## Предлагаемая схема для ревью

Знак `?` означает допустимый SQL NULL. Остальные поля обязательны. Идентификаторы справочников и точек — положительные identity, первичные ключи. Для PostGIS порядок осей — долгота, широта.

| Таблица | Поля и связи |
| --- | --- |
| admin_okrug | id integer, name text, short_name text, geom geometry(MultiPolygon,4326) |
| district | id integer, ao_id integer → admin_okrug.id, name text, geom geometry(MultiPolygon,4326). Уникальная пара (id, ao_id) для проверки согласованности ссылок |
| wifi_access_point | id bigint, external_id text UNIQUE из global_id, name text, address text, geom geometry(Point,4326), ao_id integer? → admin_okrug.id, district_id integer? → district.id |
| Дополнительные поля wifi_access_point | status text (ACTIVE, INACTIVE, UNKNOWN), access_point_count integer ≥ 1, coverage_radius_m integer ≥ 0, network_name text, access_type text, source_updated_at date? |

Если обе ссылки точки заполнены, составной внешний ключ (district_id, ao_id) должен соответствовать district(id, ao_id). Если район неизвестен, округ может быть известен. Отсутствие точки в очередном файле не удаляет её. Обновление по external_id сохраняет внутренний id. Политику деактивации для полного снимка требуется согласовать отдельно от частичной загрузки.

### Журнал и отклонения

| Таблица | Поля и ограничения |
| --- | --- |
| import_job | id uuid PK, dataset text из ImportDataset, file_name varchar(255) без пути, started_by uuid? → app_user.id (NULL для CLI и расписания), created_at timestamptz, started_at timestamptz?, finished_at timestamptz? |
| Состояние import_job | status text из ImportStatus, stage text? из ImportStage, failure_reason text? только для FAILED. Один PENDING или RUNNING на набор через частичную уникальность dataset. Одновременно выполняется максимум один RUNNING для всех наборов |
| Счётчики import_job | rows_read, rejected, skipped_outside_moscow — bigint с началом 0. inserted и updated — bigint? до фиксации слияния. Все известные счётчики неотрицательны |
| import_rejection | job_id uuid → import_job.id, source_line bigint ≥ 1, field text?, message text, source_row text. Первичный ключ (job_id, source_line). Одно отклонение на строку с причиной и исходными данными для выгрузки FR-IMP-08 |

PENDING и DONE имеют пустой stage. RUNNING проходит READING, MERGING и RECALCULATING. FAILED сохраняет этап сбоя. DONE возможен после пересчёта, когда оба результата слияния известны и rows_read = inserted + updated + rejected + skipped_outside_moscow. Заголовки исключаются. Строки вне Москвы считаются отдельно. Доступ к исходным строкам ограничивается на уровне сервиса. В диагностике не публикуются значения строк.

### Промежуточная таблица Wi-Fi

Предложенный порядок COPY для FR-IMP-04 в wifi_access_point_stage:

```text
job_id, record_number, source_line, external_id, name, address,
longitude, latitude, status, access_point_count, coverage_radius_m,
network_name, access_type, source_updated_at, ao_id, district_id
```

job_id — uuid со ссылкой на import_job. record_number и source_line — положительные bigint. Первичный ключ (job_id, record_number). Значения после метаданных — text до преобразования, NULL допускается для source_updated_at, ao_id и district_id. Вход — подготовленные строки. На слияние поступает одна строка на (job_id, external_id). Последующие повторы ключа в файле попадают в отклонения FR-IMP-05. Слияние и очистка ограничены текущим job_id. Сбой чтения или слияния оставляет целевые данные без изменений.

## Приёмка реализации

| Исходное состояние | Действие | Ожидаемый результат |
| --- | --- | --- |
| Пустая БД FR-DB-01 | Запустить миграции | В истории все версии успешны, pending пуст, типы, права и ограничения соответствуют согласованной схеме |
| Схема master с пользователем и отчётом | Выполнить обновление и повторный запуск | Данные и связи сохранены. Повторный запуск не применяет версии заново |
| Копия БД с несовпадающей контрольной суммой | Запустить проверку Flyway | Запуск остановлен, автоматического clean или repair нет |
| Точка с известным ключом | Повторить INSERT без разрешения конфликта, затем отдельно выполнить upsert | Дубликат отклонён, upsert сохраняет id |
| Два задания | Записать одинаковый номер записи в разные задания, очистить одно | Данные второго задания сохранены |

До реализации согласовать с №1 геометрию границ и деактивацию точек, с владельцем импорта — срок хранения исходных строк и механизм возобновления FR-IMP-09. Проверки реализации на Testcontainers относятся к отдельному этапу DevOps.
