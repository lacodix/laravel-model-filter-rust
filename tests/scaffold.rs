#![cfg(feature = "scaffold")]

use lacodix_laravel_model_filter::scaffold::FilterScaffolding;
use laravel::testing::prelude::*;

#[tokio::test]
async fn prints_typed_declarations_without_writing_a_file() {
    let app = Application::configure()
        .for_testing("./")
        .with_providers(|providers| {
            providers.add(FilterScaffolding);
        })
        .create();
    app.command("make:filter timeframe")
        .await
        .assert_successful()
        .assert_output_contains("PivotWindow::timestamp");
    app.command("make:filter numeric")
        .await
        .assert_successful()
        .assert_output_contains("NumericMode::Between");
    app.command("make:filter unknown")
        .await
        .assert_exit_code(2)
        .assert_error_output_contains("Choose custom");
}
