use lacodix_laravel_model_filter::{
    DEFAULT_GROUP, Filter, FilterSet, Input, NumericMode, Preset, PresetState, SelectMode,
};
use laravel::db::col;
use serde_json::json;

#[test]
fn presets_and_option_metadata_do_not_change_query_authority() {
    let set = FilterSet::<()>::new()
        .filter(
            Filter::numeric_expr::<i64>("range", col("score"), NumericMode::Between, None, None)
                .presets([Preset {
                    label: "Low".into(),
                    values: json!([null, 5000]),
                }]),
        )
        .filter(
            Filter::select_expr(
                "tag",
                col("tag_id"),
                SelectMode::Equal,
                [("7".into(), "Seven".into(), 7_i64)],
                None,
            )
            .option_meta("7", json!({"color":"blue"}))
            .option_meta("not_allowed", json!({"color":"red"})),
        )
        .filter(
            Filter::select_expr(
                "denied",
                col("secret"),
                SelectMode::Equal,
                [("yes".into(), "Yes".into(), 1_i64)],
                None,
            )
            .applicable(false),
        );
    let meta: Vec<_> = set.metadata(DEFAULT_GROUP).unwrap().collect();
    assert_eq!(
        meta[0].preset_state(&json!(["", "5000"])),
        PresetState::Preset(0)
    );
    assert_eq!(meta[0].preset_state(&json!([null, ""])), PresetState::None);
    assert_eq!(meta[0].preset_state(&json!([1, 84])), PresetState::Custom);
    assert_eq!(meta[1].options.len(), 1);
    assert_eq!(meta[1].options[0].meta, json!({"color":"blue"}));
    assert!(
        set.prepare(
            &Input::from_query("tag=not_allowed&denied=yes").unwrap(),
            DEFAULT_GROUP
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn an_immutable_definition_can_prepare_parallel_requests() {
    let set = FilterSet::<()>::new().filter(Filter::numeric_expr::<i64>(
        "range",
        col("score"),
        NumericMode::Between,
        None,
        None,
    ));
    std::thread::scope(|scope| {
        for (wire, names) in [
            ("range[]=1&range[]=5", vec!["range"]),
            ("range[]=not-numeric&range[]=9", vec![]),
            ("unknown=1", vec![]),
        ] {
            let set = &set;
            scope.spawn(move || {
                let input = Input::from_query(wire).unwrap();
                assert_eq!(
                    set.prepare(&input, DEFAULT_GROUP)
                        .unwrap()
                        .query_names()
                        .collect::<Vec<_>>(),
                    names
                );
            });
        }
    });
}
