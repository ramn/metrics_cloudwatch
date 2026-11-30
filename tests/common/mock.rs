#![allow(unused)]
use std::sync::{Arc, Mutex};

use futures_util::FutureExt;
use metrics_cloudwatch::{BoxError, BoxFuture, CloudWatch, MetricDatum};

/// Records each `PutMetricData` call as `(namespace, data)`.
#[derive(Clone, Default)]
pub struct MockCloudWatchClient {
    pub put_metric_data: Arc<Mutex<Vec<(String, Vec<MetricDatum>)>>>,
}

impl CloudWatch for MockCloudWatchClient {
    fn put_metric_data(
        &self,
        namespace: &str,
        data: Vec<MetricDatum>,
    ) -> BoxFuture<'_, Result<(), BoxError>> {
        let mut m = self.put_metric_data.lock().unwrap();
        m.push((namespace.to_owned(), data));
        async { Ok(()) }.boxed()
    }
}
