#![cfg(feature = "views")]

use lacodix_laravel_model_filter::{
    DEFAULT_GROUP, Filter, FilterSet, Input, NumericMode, SelectMode, TextMode,
    views::{FilterViews, controls},
};
use laravel::{Application, db::col};

#[laravel::model::model]
struct Item {
    id: i64,
    featured: bool,
}

#[tokio::test]
async fn detached_controls_escape_input_and_use_query_string_names() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing("./")
        .with_providers(|providers| {
            providers.add(FilterViews);
        })
        .create();
    app.scope(async || {
        let fields = FilterSet::<()>::new()
            .filter(Filter::text_expr("title", col("title"), TextMode::Equal).label("<Title>"))
            .filter(Filter::numeric_expr::<i64>(
                "score",
                col("score"),
                NumericMode::Between,
                None,
                None,
            ))
            .filter(Filter::select_expr(
                "tag",
                col("tag"),
                SelectMode::Contains,
                [("1".into(), "One".into(), 1_i64)],
                None,
            ))
            .filter(Filter::text_expr("private", col("private"), TextMode::Equal).visible(false));
        let input = Input::from_query("title=%22%3Cx%3E&score[]=0&score[]=9&tag[]=1").unwrap();
        let html = controls(
            fields.metadata(DEFAULT_GROUP).unwrap(),
            &input,
            Some("listing"),
        )
        .render()?
        .into_string();
        assert!(html.contains("&lt;Title&gt;"), "{html}");
        assert!(!html.contains("<x>"), "{html}");
        assert!(html.contains("name=\"score[]\" value=\"0\""), "{html}");
        assert!(html.contains("name=\"tag[]\""), "{html}");
        assert!(html.contains("value=\"1\" selected"), "{html}");
        assert!(html.contains("form=\"listing\""), "{html}");
        assert!(!html.contains("private"));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn numeric_controls_do_not_turn_invalid_booleans_into_numbers() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing("./")
        .with_providers(|providers| {
            providers.add(FilterViews);
        })
        .create();
    app.scope(async || {
        let fields = FilterSet::<()>::new()
            .filter(Filter::numeric_expr::<i64>(
                "score",
                col("score"),
                NumericMode::Equal,
                None,
                None,
            ))
            .filter(Filter::numeric_expr::<i64>(
                "range",
                col("score"),
                NumericMode::Between,
                None,
                None,
            ));
        let input = Input::new(
            serde_json::json!({"score": true, "range": [true, 5]})
                .as_object()
                .unwrap()
                .clone(),
        );
        assert!(fields.prepare(&input, DEFAULT_GROUP).unwrap().is_empty());
        let html = controls(fields.metadata(DEFAULT_GROUP).unwrap(), &input, None)
            .render()?
            .into_string();
        assert!(html.contains("name=\"score\" value=\"\""), "{html}");
        assert_eq!(
            html.matches("name=\"range[]\" value=\"\"").count(),
            2,
            "{html}"
        );
        Ok(())
    })
    .await
}

#[tokio::test]
async fn named_flags_render_the_same_truth_value_as_the_query() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing("./")
        .with_providers(|providers| {
            providers.add(FilterViews);
        })
        .create();
    app.scope(async || {
        let fields = FilterSet::new().filter(Filter::options(
            "flags",
            [("featured".into(), Item::featured)],
        ));
        for (wire, selection) in [
            ("flags[featured]=", "value=\"0\" selected"),
            ("flags[featured]=0", "value=\"0\" selected"),
            ("flags[featured]=false", "value=\"1\" selected"),
            ("", "value=\"\" disabled selected"),
        ] {
            let input = Input::from_query(wire).unwrap();
            let html = controls(fields.metadata(DEFAULT_GROUP).unwrap(), &input, None)
                .render()?
                .into_string();
            assert!(html.contains(selection), "{wire}: {html}");
        }
        Ok(())
    })
    .await
}
