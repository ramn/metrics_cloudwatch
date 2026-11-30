//! What the backend hands to a [`CloudWatch`](crate::CloudWatch) client: one
//! value per `MetricDatum` in a `PutMetricData` call.

use std::time::SystemTime;

use crate::Resolution;

/// One CloudWatch metric datum.
#[derive(Clone, Debug, PartialEq)]
pub struct MetricDatum {
    pub metric_name: String,
    pub dimensions: Vec<Dimension>,
    pub timestamp: SystemTime,
    /// CloudWatch unit name, e.g. `Bytes`; `None` sends no unit.
    pub unit: Option<String>,
    pub storage_resolution: Resolution,
    pub value: MetricValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dimension {
    pub name: String,
    pub value: String,
}

/// The two shapes the backend sends: an aggregate (counters, gauges) or
/// distinct values with their counts (histograms).
#[derive(Clone, Debug, PartialEq)]
pub enum MetricValue {
    Statistics(StatisticSet),
    Values { values: Vec<f64>, counts: Vec<f64> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatisticSet {
    pub sample_count: f64,
    pub sum: f64,
    pub minimum: f64,
    pub maximum: f64,
}
