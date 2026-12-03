# PHP test mapping

Baseline executed in an isolated PHP clone: 541 passed, 1,326 assertions. This ledger maps **all 45 PHP suite files** to Rust coverage by behavior, not by framework-specific assertion count. `Partial` means remaining cases are not claimed covered.

| PHP `tests/Unit/` file | Native test target / disposition |
| --- | --- |
| `BelongsToFilterTest.php` | `compatibility`: selection on the typed scalar foreign key; automatic options retrieval left to caller. Partial. |
| `BelongsToManyFilterTest.php` | `relations`: membership and exclusion, logical scope; richer scalar/multi oracles remain. Partial. |
| `BelongsToManyTimeframeFilterNoDatesTest.php` | `relations`: NULL bounds and ever/never; full mode+catalog combination not repeated. Partial. |
| `BelongsToManyTimeframeFilterTest.php` | `relations`: all 17 original cardinality assertions from the shared day/month/year fixture plus a fractional boundary regression. |
| `BooleanFilterTest.php` | `filtering`/`compatibility`: scoped truthy and false submissions; direct population and exact PHP binding objects not applicable. |
| `DateFilterTest.php` | `compatibility`: PHP-derived counts and validation; `drivers`: temporal comparisons on actual dialects. |
| `DefaultSortTest.php` | `compatibility`: default desc, explicit asc and list shorthand. |
| `DetachedFormTest.php` | `views`: caller-provided form association; stable reserved Blade dummy ID not present. |
| `FilterGroupsTest.php` | `compatibility`/`filtering`: fallback, named group isolation and visibility. `drivers`: grouped OR is a Rust feature. |
| `FilterMetaTest.php` | Metadata/preset tests; recursive merging, lazy resolution and bound-model caching intentionally not ported. Partial. |
| `FilterTest.php` | `filtering`: string and composed predicates. Original four count oracles and full flag map remain. Partial. |
| `FilterViewTest.php` | `views`: rendered labels, escaped input, range/multi names. Blade markup and built-in JS presets are not ported. Partial. |
| `MultiSelectFilterTest.php` | `compatibility`: membership, exclusion and invalid list; SQL NULL rules separately tested. |
| `NumericFilterTest.php` | `compatibility`: PHP-derived count matrix and min/max; `filtering`: scoped outside range. |
| `PreparedFiltersTest.php` | `filtering`/`compatibility`: names and count, group, scope and visibility. PHP mapper/cloning lifecycle not applicable; more reuse tests desirable. Partial. |
| `PrepopulationTest.php` | Deferred as a product-provided adapter: Rust consumers produce their own scoped catalog with the native builder. |
| `PresetFilterTest.php` | Metadata/preset tests: normalized None/index/custom. Laravel runtime dynamic presets/JS not applicable. Partial. |
| `RelationFilterTest.php` | `relations`: typed path including nested native `EXISTS`, with caller scope. |
| `RuleInOptionsTest.php` | `compatibility`: comma, quote and leading-space choices, rejection and exact wire matching. PHP validation object and full timeframe variants not repeated. Partial. |
| `SearchByQueryStringTest.php` | `compatibility`: search field scalar/list/map; `drivers`: nested field input. Custom renaming supported through Config; original oracle remains. Partial. |
| `SearchLiteralTest.php` | `relations`/`drivers`: real insensitive literal matches and case-sensitive basics; PHP Unicode/GLOB and escaped-sensitive differences documented. Partial. |
| `SearchNestedTest.php` | `relations`/`drivers`: child and grandchild filters with scope and mode override. Original exhaustive per-mode counts remain. Partial. |
| `SearchStrategyTest.php` | `relations`/`filtering`: custom condition grouping, nested search and tenant scoping. Complete strategy dispatch matrix remains. Partial. |
| `SearchTest.php` | `compatibility`: field selection, mixed mode override and invalid/unknown fields; full mode matrix remains. Partial. |
| `SelectFilterNullableTest.php` | `compatibility`: NULL equality/inverse/list and sentinel guard. |
| `SelectFilterTest.php` | `compatibility`: known/unknown selection and Reject/Ignore. |
| `Shape/BelongsToFilterShapeTest.php` | Typed base-column `select` design; the exact PHP shape assertion has no Rust equivalent test yet. Partial. |
| `Shape/BelongsToManyFilterShapeTest.php` | `relations`: native execution of correlated membership; join/binding count oracle remains. Partial. |
| `Shape/BelongsToManyTimeframeFilterShapeTest.php` | `relations`: native execution of pivot correlation. Exact SQL and binding checks remain. Partial. |
| `Shape/BooleanFilterShapeTest.php` | Intended to test named options. PHP shape/binding assertion remains; empty nested option form handling explained in guide. Partial. |
| `Shape/DateFilterShapeTest.php` | `compatibility`, `drivers`: date results on real drivers. Direct invalid empty-date binding is intentionally not ported. |
| `Shape/EnumFilterShapeTest.php` | Reuse caller-defined typed select oracle; PHP enum reflection/SQL shape test not separately reproduced. Partial. |
| `Shape/FilterInputContractTest.php` | `input`, `filtering`, `compatibility`: malformed shapes, true/false and single/list scope behavior. Direct `populate`, exception-message validation and mutation lifecycle not applicable. Partial. |
| `Shape/FilterInputScopeContractTest.php` | `input`, `filtering`, `compatibility`: URL/list/map and Ignore/Reject. Full all-filter malformed matrix remains. Partial. |
| `Shape/NumericFilterShapeTest.php` | `compatibility`: native result matrix. Direct empty-number binding differs by design. |
| `Shape/OptionFilterInputContractTest.php` | Typed `options` semantics; actual PHP shape regression needs expanded Rust coverage. Partial. |
| `Shape/RelationFilterInputContractTest.php` | `relations`: native expected row IDs. PHP's direct absent-input existence is intentionally not ported. |
| `Shape/SelectFilterShapeTest.php` | `compatibility`: checked against row membership; exact SQL shape not asserted here. |
| `Shape/StringFilterShapeTest.php` | `filtering`: bound conditions and actual rows; no exact PHP wildcard string comparison. Partial. |
| `Shape/TimeframeFilterInputContractTest.php` | `relations`: native mode validation and meaning; unusual direct and inverse-list shapes differ or remain. Partial. |
| `Shape/TrashedFilterShapeTest.php` | `relations`: explicit archive visibility preserves tenant predicates; no PHP global scope mutation. |
| `SingleFieldFilterTest.php` | Constructor/input key/qualified `Column<M,T>` rather than mutable PHP field/setter/reflection. |
| `SortTest.php` | `compatibility`: result ordering and unknown key; `drivers`: compound search and sort. |
| `SortableFieldsTest.php` | `compatibility`: public metadata and default direction. |
| `SqlAssertTest.php` | Not applicable as a PHP utility implementation; use native `to_sql` plus Rust assertions. Test semantic boundaries rather than formatting/provided Pest extensions. |

Harness files (`Pest.php`, `TestCase.php`, factories, models, and test filter classes) are fixtures, not APIs. Rust uses minimal configured Laravel applications, explicit records and isolated databases. See [porting process](porting-process.md) for what must be verified before publication.
