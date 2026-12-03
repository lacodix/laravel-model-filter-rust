use lacodix_laravel_model_filter::Input;
use serde_json::json;

#[test]
fn decodes_php_form_shapes_with_order() {
    let input = Input::from_query("q=bird+song&tags[]=1&tags[]=2&range[2]=10&range[4]=30&flags[public]=0&sort[title]=DESC&sort[]=id&text=%C3%B6").unwrap();
    let fields = input.fields();
    assert_eq!(fields["q"], "bird song");
    assert_eq!(fields["tags"], json!(["1", "2"]));
    assert_eq!(fields["range"], json!({"2":"10","4":"30"}));
    assert_eq!(fields["flags"], json!({"public":"0"}));
    assert_eq!(fields["sort"], json!({"title":"DESC","0":"id"}));
    assert_eq!(fields["text"], "ö");
}

#[test]
fn rejects_ambiguous_or_malformed_query_strings() {
    for query in [
        "x=1&x=2",
        "x=1&x[]=2",
        "x[=2",
        "x=%C3",
        "x=%GG",
        "x[a][b][c][d][e][f][g][h][i]=0",
        "x[0]=1&x[0]=2",
    ] {
        assert!(Input::from_query(query).is_err(), "{query}");
    }
}
