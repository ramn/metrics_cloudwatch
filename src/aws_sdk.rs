//! [`CloudWatch`] for the AWS SDK client.

use aws_sdk_cloudwatch::{Client, error::DisplayErrorContext, primitives::DateTime, types};
use aws_smithy_types_convert::date_time::DateTimeExt;
use futures_util::FutureExt;

use crate::{BoxError, BoxFuture, CloudWatch, MetricDatum, MetricValue};

impl CloudWatch for Client {
    fn put_metric_data(
        &self,
        namespace: &str,
        data: Vec<MetricDatum>,
    ) -> BoxFuture<'_, Result<(), BoxError>> {
        let put = self
            .put_metric_data()
            .namespace(namespace)
            .set_metric_data(Some(data.into_iter().map(to_sdk).collect()));
        async move {
            put.send()
                .await
                .map(|_| ())
                // Keep the error code in the message; retries look for "Throttling".
                .map_err(|e| DisplayErrorContext(&e).to_string().into())
        }
        .boxed()
    }
}

fn to_sdk(datum: MetricDatum) -> types::MetricDatum {
    let dimensions = datum
        .dimensions
        .into_iter()
        .map(|d| {
            types::Dimension::builder()
                .name(d.name)
                .value(d.value)
                .build()
        })
        .collect();
    let timestamp = chrono::DateTime::<chrono::offset::Utc>::from(datum.timestamp);
    let builder = types::MetricDatum::builder()
        .metric_name(datum.metric_name)
        .set_dimensions(Some(dimensions))
        .timestamp(DateTime::from_chrono_utc(timestamp))
        .storage_resolution(datum.storage_resolution.as_secs() as i32)
        .set_unit(datum.unit.map(|u| types::StandardUnit::from(u.as_str())));
    match datum.value {
        MetricValue::Statistics(s) => builder.statistic_values(
            types::StatisticSet::builder()
                .sample_count(s.sample_count)
                .sum(s.sum)
                .minimum(s.minimum)
                .maximum(s.maximum)
                .build(),
        ),
        MetricValue::Values { values, counts } => {
            builder.set_values(Some(values)).set_counts(Some(counts))
        }
    }
    .build()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;
    use crate::{Dimension, Resolution, StatisticSet};

    #[test]
    fn converts_every_field() {
        let datum = |value| MetricDatum {
            metric_name: "requests".into(),
            dimensions: vec![Dimension {
                name: "env".into(),
                value: "prod".into(),
            }],
            timestamp: UNIX_EPOCH + Duration::from_secs(1_700_000_000),
            unit: Some(crate::Unit::Count),
            storage_resolution: Resolution::Second,
            value,
        };

        let stats = to_sdk(datum(MetricValue::Statistics(StatisticSet {
            sample_count: 1.0,
            sum: 3.0,
            minimum: 1.0,
            maximum: 2.0,
        })));
        assert_eq!(stats.metric_name(), Some("requests"));
        assert_eq!(
            stats.dimensions(),
            [types::Dimension::builder()
                .name("env")
                .value("prod")
                .build()]
        );
        assert_eq!(stats.timestamp().map(|t| t.secs()), Some(1_700_000_000));
        assert_eq!(stats.unit(), Some(&types::StandardUnit::Count));
        assert_eq!(stats.storage_resolution(), Some(1));
        assert_eq!(
            stats.statistic_values(),
            Some(
                &types::StatisticSet::builder()
                    .sample_count(1.0)
                    .sum(3.0)
                    .minimum(1.0)
                    .maximum(2.0)
                    .build()
            )
        );

        let values = to_sdk(datum(MetricValue::Values {
            values: vec![1.0, 2.0],
            counts: vec![3.0, 4.0],
        }));
        assert_eq!(values.values(), [1.0, 2.0]);
        assert_eq!(values.counts(), [3.0, 4.0]);
        assert_eq!(values.statistic_values(), None);
    }
}
