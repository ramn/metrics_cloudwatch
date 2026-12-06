use std::time::Duration;

use futures_util::FutureExt;
use metrics_cloudwatch::{Dimension, MetricDatum, MetricValue, StatisticSet};

use common::MockCloudWatchClient;

mod common;

use anyhow::Result;

fn dim(name: &str, value: &str) -> Dimension {
    Dimension {
        name: name.to_owned(),
        value: value.to_owned(),
    }
}

/// `(values, counts)` of a histogram datum; empty for statistic sets.
fn values_counts(m: &MetricDatum) -> (&[f64], &[f64]) {
    match &m.value {
        MetricValue::Values { values, counts } => (values, counts),
        MetricValue::Statistics(_) => (&[], &[]),
    }
}

#[tokio::test]
async fn test_flush_on_shutdown() -> Result<()> {
    let client = MockCloudWatchClient::default();

    tokio::time::pause();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let backend_fut = metrics_cloudwatch::Builder::new()
        .cloudwatch_namespace("test-ns")
        .default_dimension("dimension", "default")
        .send_interval_secs(1)
        .storage_resolution(metrics_cloudwatch::Resolution::Second)
        .shutdown_signal(Box::pin(rx.map(|_| ())))
        .init_future_mock(client.clone(), metrics::set_global_recorder)
        .await?;

    let joinhandle = tokio::spawn(backend_fut);
    tokio::time::sleep(Duration::from_millis(5)).await;

    for i in 0..150 {
        metrics::histogram!("test").record(i);
        metrics::counter!("count").increment(1);
    }
    metrics::histogram!("test").record(0.0);
    metrics::histogram!("test").record(200.0);
    metrics::histogram!("labels", "label" => "1", "@unknown_@_label_is_skipped" => "abc")
        .record(111.0);
    metrics::histogram!("labels2", "dimension" => "", "label" => "1").record(111.0);
    metrics::histogram!("bytes", "@unit" => metrics_cloudwatch::Unit::Bytes).record(200.0);
    metrics::gauge!("gauge").set(100.0);
    metrics::gauge!("gauge").set(200.0);
    // Non-finite gauge values are dropped; CloudWatch would reject the batch.
    metrics::gauge!("gauge").set(f64::NAN);
    metrics::gauge!("gauge").increment(f64::INFINITY);
    metrics::gauge!("gauge").decrement(f64::NEG_INFINITY);
    // Unknown units are dropped, the datum is still sent.
    metrics::histogram!("bad_unit", "@unit" => "Bogus").record(1.0);

    tokio::time::sleep(Duration::from_millis(5)).await;

    // Send shutdown signal
    tx.send(()).unwrap();
    joinhandle.await?;

    let actual = client.put_metric_data.lock().unwrap();
    assert_eq!(actual.len(), 1);

    let (namespace, metric_data) = &actual[0];
    assert_eq!(namespace, "test-ns");

    assert_eq!(metric_data.len(), 8);
    let value_metric = metric_data
        .iter()
        .find(|m| m.metric_name == "test" && values_counts(m).1.len() == 150)
        .unwrap();
    assert_eq!(values_counts(value_metric).1.len(), 150);
    assert_eq!(values_counts(value_metric).0.len(), 150);
    assert_eq!(value_metric.dimensions, vec![dim("dimension", "default")]);

    let dim_metric = metric_data
        .iter()
        .find(|m| m.metric_name == "labels")
        .unwrap();
    assert_eq!(
        dim_metric.dimensions,
        vec![dim("dimension", "default"), dim("label", "1")]
    );

    let dim_metric2 = metric_data
        .iter()
        .find(|m| m.metric_name == "labels2")
        .unwrap();
    assert_eq!(dim_metric2.dimensions, vec![dim("label", "1")]);

    let count_metric = metric_data
        .iter()
        .find(|m| m.metric_name == "test" && values_counts(m).1.len() == 1)
        .unwrap();
    assert_eq!(values_counts(count_metric).1.len(), 1);
    assert_eq!(values_counts(count_metric).0.len(), 1);
    assert_eq!(value_metric.dimensions, vec![dim("dimension", "default")]);

    let count_data = metric_data
        .iter()
        .find(|m| m.metric_name == "count")
        .unwrap();

    assert_eq!(
        count_data.value,
        MetricValue::Statistics(StatisticSet {
            sample_count: 1.0,
            sum: 150.0,
            maximum: 150.0,
            minimum: 150.0,
        })
    );
    assert_eq!(count_data.unit, Some(metrics_cloudwatch::Unit::Count));

    let bytes_data = metric_data
        .iter()
        .find(|m| m.metric_name == "bytes")
        .unwrap();
    assert_eq!(bytes_data.unit, Some(metrics_cloudwatch::Unit::Bytes));

    let bad_unit_data = metric_data
        .iter()
        .find(|m| m.metric_name == "bad_unit")
        .unwrap();
    assert_eq!(bad_unit_data.unit, None);

    let count_data = metric_data
        .iter()
        .find(|m| m.metric_name == "gauge")
        .unwrap();

    assert_eq!(
        count_data.value,
        MetricValue::Statistics(StatisticSet {
            sample_count: 1.0,
            sum: 200.0,
            maximum: 200.0,
            minimum: 100.0,
        })
    );

    Ok(())
}
