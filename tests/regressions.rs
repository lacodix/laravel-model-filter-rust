use lacodix_laravel_model_filter::{
    Config, DEFAULT_GROUP, Error, Filter, FilterSet, Input, NumericMode, SearchField,
    SearchLimitBehavior, SearchMode, SelectMode, Sort, Validation,
};
use laravel::{db::col, numeric::Decimal, str::Ulid};
use serde_json::{Value, json};

fn map(value: Value) -> Input {
    Input::new(value.as_object().unwrap().clone())
}

#[test]
fn ulid_catalog_wire_keys_can_keep_legacy_case() {
    let wire = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let id: Ulid = wire.parse().unwrap();
    let current = id.to_string();
    assert_eq!(current, wire.to_ascii_lowercase());

    let set = |key| {
        FilterSet::<()>::new().filter(
            Filter::select_expr(
                "id",
                col("id"),
                SelectMode::Equal,
                [(key, "Item".into(), id)],
                None,
            )
            .validation(Validation::Reject),
        )
    };
    let saved = map(json!({"id": wire}));
    assert!(matches!(
        set(current).prepare(&saved, DEFAULT_GROUP),
        Err(Error::InvalidFilter { .. })
    ));
    assert!(
        !set(wire.into())
            .prepare(&saved, DEFAULT_GROUP)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn named_search_overrides_cannot_displace_a_custom_strategy() {
    let set = FilterSet::<()>::new()
        .searchable(SearchField::expression(
            "ordinary",
            col("title"),
            SearchMode::Like,
        ))
        .searchable(SearchField::custom("custom", |term| {
            Ok(Some(col("code").eq(term.text)))
        }));
    for selection in [
        json!({"custom":null}),
        json!({"custom":[1]}),
        json!([null, "custom"]),
    ] {
        let input = map(json!({"search":"bird", "search_for":selection}));
        assert!(!set.prepare(&input, DEFAULT_GROUP).unwrap().is_empty());
    }
    let invalid = map(json!({"search":"bird", "search_for":{"ordinary":null}}));
    assert!(matches!(
        set.prepare(&invalid, DEFAULT_GROUP),
        Err(Error::InvalidQueryOption)
    ));
    let selection = map(json!({"search":"bird", "search_for":[null]}));
    assert!(set.prepare(&selection, DEFAULT_GROUP).unwrap().is_empty());
}

#[test]
fn search_limits_and_native_literal_boundaries_are_explicit() {
    let field = || {
        SearchField::<()>::expression("title", col("title"), SearchMode::StartsWithCaseSensitive)
    };
    let spec = FilterSet::new().searchable(field()).config(Config {
        max_search_characters: Some(12),
        max_search_terms: Some(2),
        on_search_limit: SearchLimitBehavior::Reject,
        literal_search: true,
        skip_zero_search: false,
        ..Config::default()
    });
    let prepare = |query| spec.prepare(&Input::from_query(query).unwrap(), DEFAULT_GROUP);
    assert!(!prepare("search=0").unwrap().is_empty());
    assert!(!prepare("search=bird+song").unwrap().is_empty());
    assert!(matches!(
        prepare("search=one+two+three"),
        Err(Error::SearchLimit)
    ));
    assert!(matches!(
        prepare("search=abcdefghijklmn"),
        Err(Error::SearchLimit)
    ));
    assert!(matches!(
        prepare("search=100%25"),
        Err(Error::UnsupportedLiteralSearch)
    ));
}

#[test]
fn numbers_validate_the_bound_type_without_float_rounding() {
    let catalog = FilterSet::<()>::new()
        .filter(
            Filter::numeric_expr::<f32>("float", col("float"), NumericMode::Equal, None, None)
                .validation(Validation::Reject),
        )
        .filter(
            Filter::numeric_expr::<Decimal>(
                "decimal",
                col("decimal"),
                NumericMode::Equal,
                Some("1.0000000000000000001".parse().unwrap()),
                None,
            )
            .validation(Validation::Reject),
        );
    let prepare = |query| catalog.prepare(&Input::from_query(query).unwrap(), DEFAULT_GROUP);
    assert!(
        matches!(prepare("float=1e40"), Err(Error::InvalidFilter { filter }) if filter == "float")
    );
    assert!(
        matches!(prepare("decimal=1.0000000000000000000"), Err(Error::InvalidFilter { filter }) if filter == "decimal")
    );
    assert!(!prepare("decimal=1.0000000000000000001").unwrap().is_empty());
}

#[test]
fn numeric_filters_reject_programmatic_booleans() {
    for (mode, invalid, valid) in [
        (NumericMode::Equal, json!(true), json!(1)),
        (NumericMode::Between, json!([true, "5"]), json!([1, "5"])),
    ] {
        let set = FilterSet::<()>::new().filter(
            Filter::numeric_expr::<i64>("score", col("score"), mode, None, None)
                .validation(Validation::Reject),
        );
        assert!(matches!(
            set.prepare(&map(json!({"score":invalid})), DEFAULT_GROUP),
            Err(Error::InvalidFilter { .. })
        ));
        assert!(
            !set.prepare(&map(json!({"score":valid})), DEFAULT_GROUP)
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn numeric_object_keys_resolve_search_and_sort_list_entries() {
    let search = FilterSet::<()>::new().searchable(SearchField::expression(
        "title",
        col("title"),
        SearchMode::Like,
    ));
    let sort = FilterSet::<()>::new().sortable(Sort::expression("score", col("score")));
    for key in ["0", "01", "-1", "1e2"] {
        let wire = format!("search=bird&search_for[{key}]=title");
        assert!(
            !search
                .prepare(&Input::from_query(&wire).unwrap(), DEFAULT_GROUP)
                .unwrap()
                .is_empty(),
            "{wire}"
        );
        let wire = format!("sort[{key}]=score");
        assert!(
            !sort
                .prepare(&Input::from_query(&wire).unwrap(), DEFAULT_GROUP)
                .unwrap()
                .is_empty(),
            "{wire}"
        );
    }
}

#[test]
fn scalar_choices_do_not_advertise_the_absence_key() {
    let filter = Filter::<()>::select_expr(
        "tag",
        col("tag"),
        SelectMode::Equal,
        [
            ("".into(), "Unreachable".into(), "other"),
            ("empty".into(), "Empty tag".into(), ""),
        ],
        None,
    );
    assert_eq!(
        filter
            .metadata()
            .options
            .iter()
            .map(|option| option.value.as_str())
            .collect::<Vec<_>>(),
        ["empty"]
    );
    let set = FilterSet::new().filter(filter);
    assert!(
        set.prepare(&Input::from_query("tag=").unwrap(), DEFAULT_GROUP)
            .unwrap()
            .is_empty()
    );
    assert!(
        !set.prepare(&Input::from_query("tag=empty").unwrap(), DEFAULT_GROUP)
            .unwrap()
            .is_empty()
    );
}
