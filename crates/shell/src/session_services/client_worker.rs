use super::client::{REQUEST_TIMEOUT, Reply, Request, RequestMode, Shared, SnapshotState};
use crate::process_host::{WorkerConnection, event_loop};
use std::{
    io,
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use workspace_protocol::{
    MAX_SERVICE_FRAME_BYTES, ServiceClientMessage, ServiceError, ServiceHostMessage,
    ServiceOperation, ServiceRequest, ServiceSessionSnapshot, ServiceValue, WorkerId,
    transport::{encode_message, read_payload},
};

pub(super) async fn run(
    connection: &'static WorkerConnection,
    mut requests: tokio::sync::mpsc::Receiver<Request>,
    shared: Arc<Shared>,
    ready: mpsc::SyncSender<io::Result<()>>,
) {
    let initial = async {
        let mut stream = connection.connect_services_async().await?.into_inner();
        let snapshot = read_snapshot(&mut stream, 1, &shared).await?;
        super::client::SessionServicesClient::decode::<storage::StorageConfig>(&snapshot.config)?;
        super::client::SessionServicesClient::decode::<Option<identity::AuthSession>>(
            &snapshot.authorization,
        )?;
        publish(&shared, snapshot);
        Ok::<_, io::Error>(stream)
    }
    .await;
    let mut stream = match initial {
        Ok(stream) => {
            let _ = ready.send(Ok(()));
            Some(stream)
        }
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut next_id = 1;
    let mut interval = tokio::time::interval(Duration::from_millis(250));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    interval.tick().await;
    loop {
        let request = tokio::select! {
            request = requests.recv() => match request { Some(request) => Some(request), None => return },
            _ = interval.tick() => None,
        };
        if stream.is_none() {
            match connection.connect_services_async().await {
                Ok(connection) => stream = Some(connection.into_inner()),
                Err(_) => {
                    failed(&shared);
                    if let Some(request) = request {
                        request.completion.finish(Err(ServiceError::Unavailable));
                    }
                    continue;
                }
            }
        }
        let wire = stream.as_mut().expect("connected services stream");
        let mut reply = None;
        if let Some(Request {
            operation,
            completion,
        }) = request
        {
            next_id += 1;
            match transact(wire, next_id, operation, completion.mode).await {
                Ok(result) if !completion.refresh_snapshot() => {
                    completion.finish(result);
                    continue;
                }
                Ok(result) => reply = Some((completion, result)),
                Err(_) => {
                    failed(&shared);
                    completion.finish(Err(ServiceError::Unavailable));
                    stream = None;
                    continue;
                }
            }
        }
        next_id += 1;
        match read_snapshot(wire, next_id, &shared).await {
            Ok(snapshot) => publish(&shared, snapshot),
            Err(_) => {
                failed(&shared);
                stream = None;
            }
        }
        if let Some((completion, result)) = reply {
            completion.finish(result);
        }
    }
}

async fn read_snapshot<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    id: u64,
    shared: &Shared,
) -> io::Result<ServiceSessionSnapshot> {
    // A lost reply must not strand busy files or system status subscriptions.
    let released_components = shared
        .released_components
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let count = released_components.len();
    let operation = ServiceOperation::ReadSessionSnapshot {
        released_components,
    };
    let value = transact(stream, id, operation, RequestMode::Async)
        .await?
        .map_err(super::client::service_error)?;
    if count > 0 {
        shared
            .released_components
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .drain(..count);
    }
    match value {
        ServiceValue::Versioned { value, .. } => {
            event_loop::codec(move || serde_json::from_value(value).map_err(io::Error::other)).await
        }
        ServiceValue::Empty => Err(io::ErrorKind::InvalidData.into()),
    }
}

// A move may take longer than a normal RPC. Its caller is a ServiceJobs thread,
// so keep the regular connection available and wait for the actual result.
pub(super) fn request_undo(
    worker: WorkerId,
    operation: ServiceOperation,
) -> io::Result<ServiceValue> {
    let connection = WorkerConnection::current()
        .filter(|connection| connection.worker() == worker)
        .ok_or_else(|| super::client::service_error(ServiceError::Unavailable))?;
    event_loop::runtime()
        .block_on(async {
            let mut stream = connection.connect_services_async().await?.into_inner();
            exchange(&mut stream, 1, operation).await
        })
        .map_err(|_| super::client::service_error(ServiceError::Unavailable))?
        .map_err(super::client::service_error)
}

async fn transact<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    id: u64,
    operation: ServiceOperation,
    mode: RequestMode,
) -> io::Result<Reply> {
    let timeout = match mode {
        // An ambiguous timeout can leave the service busy after the caller gives up.
        RequestMode::ReserveFiles | RequestMode::FinishFiles => {
            return exchange(stream, id, operation).await;
        }
        RequestMode::Blocking { deadline, .. } => {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(Err(ServiceError::Unavailable));
            }
            remaining
        }
        RequestMode::Async => REQUEST_TIMEOUT,
    };
    tokio::time::timeout(timeout, exchange(stream, id, operation))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    id: u64,
    operation: ServiceOperation,
) -> io::Result<Reply> {
    let bytes = event_loop::codec(move || {
        encode_message(
            &ServiceClientMessage::Request(ServiceRequest { id, operation }),
            MAX_SERVICE_FRAME_BYTES,
        )
    })
    .await?;
    stream.write_all(&bytes).await?;
    let bytes = read_payload(stream, MAX_SERVICE_FRAME_BYTES).await?;
    let message: ServiceHostMessage =
        event_loop::codec(move || serde_json::from_slice(&bytes).map_err(io::Error::other)).await?;
    match message {
        ServiceHostMessage::Reply(reply) if reply.id == id => Ok(reply.result),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

pub(super) fn publish(shared: &Shared, snapshot: ServiceSessionSnapshot) {
    let mut current = shared
        .snapshot
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if current.as_ref().is_some_and(|current| {
        current
            .snapshot
            .authorization
            .as_ref()
            .ok()
            .map(|auth| auth.revision)
            != snapshot
                .authorization
                .as_ref()
                .ok()
                .map(|auth| auth.revision)
    }) {
        shared.system_refresh.store(false, Ordering::Release);
    }
    if snapshot.system_requests.as_ref().is_ok_and(|requests| {
        requests
            .value
            .get("refresh")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
    }) {
        shared.system_refresh.store(true, Ordering::Release);
    }
    if let Some(current) = current.as_mut() {
        let changed = current.failed || *current.snapshot != snapshot;
        current.failed = false;
        if !changed {
            return;
        }
        current.component_view = None;
        current.snapshot = Arc::new(snapshot);
    } else {
        *current = Some(SnapshotState {
            snapshot: Arc::new(snapshot),
            component_view: None,
            failed: false,
        });
    }
    shared.generation.fetch_add(1, Ordering::Release);
    drop(current);
    event_loop::wake();
}

pub(super) fn failed(shared: &Shared) {
    if let Ok(mut current) = shared.snapshot.lock()
        && let Some(current) = current.as_mut()
        && !current.failed
    {
        current.failed = true;
        shared.generation.fetch_add(1, Ordering::Release);
        event_loop::wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use workspace_protocol::{ServiceReply, ServiceVersion, SessionId};

    fn snapshot(authorization_revision: u64, refresh: bool) -> ServiceSessionSnapshot {
        let unavailable = Err(ServiceError::Unavailable);
        ServiceSessionSnapshot {
            authorization: Ok(ServiceVersion {
                revision: authorization_revision,
                value: serde_json::Value::Null,
            }),
            config: unavailable.clone(),
            profile: unavailable.clone(),
            home: Err(workspace_protocol::ServiceError::Forbidden),
            clock_profile: unavailable.clone(),
            clock_time: unavailable.clone(),
            files: unavailable.clone(),
            system: unavailable,
            system_requests: Ok(ServiceVersion {
                revision: 0,
                value: serde_json::json!({"active": false, "refresh": refresh}),
            }),
        }
    }

    #[tokio::test]
    async fn snapshot_survives_a_one_second_service_pause() {
        let (mut client, mut service) = tokio::io::duplex(4096);
        let expected = snapshot(1, false);
        let respond = async {
            read_payload(&mut service, MAX_SERVICE_FRAME_BYTES).await?;
            tokio::time::sleep(Duration::from_secs(1)).await;
            let reply = ServiceHostMessage::Reply(ServiceReply {
                id: 1,
                result: Ok(ServiceValue::Versioned {
                    revision: 1,
                    value: serde_json::json!(expected),
                }),
            });
            let bytes = encode_message(&reply, MAX_SERVICE_FRAME_BYTES)?;
            service.write_all(&bytes).await
        };
        let shared = Shared::default();
        let (received, ()) =
            tokio::try_join!(read_snapshot(&mut client, 1, &shared), respond).unwrap();
        assert_eq!(received, expected);
    }

    #[tokio::test]
    async fn retry_releases_after_disconnect_without_discarding_later_closes() {
        let shared = Shared::default();
        shared
            .released_components
            .lock()
            .unwrap()
            .push(SessionId(1));
        let (mut client, service) = tokio::io::duplex(4096);
        drop(service);
        assert!(read_snapshot(&mut client, 1, &shared).await.is_err());

        let (mut client, mut service) = tokio::io::duplex(4096);
        let respond = async {
            let bytes = read_payload(&mut service, MAX_SERVICE_FRAME_BYTES).await?;
            let message: ServiceClientMessage = serde_json::from_slice(&bytes)?;
            assert_eq!(
                message,
                ServiceClientMessage::Request(ServiceRequest {
                    id: 2,
                    operation: ServiceOperation::ReadSessionSnapshot {
                        released_components: vec![SessionId(1)],
                    },
                })
            );
            shared
                .released_components
                .lock()
                .unwrap()
                .push(SessionId(2));
            let reply = ServiceHostMessage::Reply(ServiceReply {
                id: 2,
                result: Ok(ServiceValue::Versioned {
                    revision: 1,
                    value: serde_json::json!(snapshot(1, false)),
                }),
            });
            service
                .write_all(&encode_message(&reply, MAX_SERVICE_FRAME_BYTES)?)
                .await
        };
        tokio::try_join!(read_snapshot(&mut client, 2, &shared), respond).unwrap();
        assert_eq!(*shared.released_components.lock().unwrap(), [SessionId(2)]);
    }

    #[tokio::test]
    async fn undo_waits_for_the_service_result_past_the_snapshot_deadline() {
        let (mut client, mut service) = tokio::io::duplex(4096);
        let operation = super::super::client::SessionServicesClient::authorized(
            ServiceOperation::UpdateFileOperations {
                operation: serde_json::json!(file_service::ExplorerSharedRequest::Undo),
            },
            7,
        );
        let expected = ServiceValue::Versioned {
            revision: 3,
            value: serde_json::json!({"undone": 1}),
        };
        let respond = async {
            read_payload(&mut service, MAX_SERVICE_FRAME_BYTES).await?;
            tokio::time::sleep(REQUEST_TIMEOUT + Duration::from_millis(100)).await;
            let reply = ServiceHostMessage::Reply(ServiceReply {
                id: 1,
                result: Ok(expected.clone()),
            });
            service
                .write_all(&encode_message(&reply, MAX_SERVICE_FRAME_BYTES)?)
                .await
        };
        let (received, ()) =
            tokio::try_join!(exchange(&mut client, 1, operation), respond).unwrap();
        assert_eq!(received, Ok(expected));
    }

    #[tokio::test]
    async fn expired_clipboard_write_is_not_sent_after_another_component_finishes() {
        use tokio::io::AsyncReadExt;
        let (mut client, mut service) = tokio::io::duplex(4096);
        let operation = ServiceOperation::WriteTextClipboard { text: "old".into() };
        let mode = RequestMode::Blocking {
            deadline: Instant::now(),
            refresh: false,
        };
        assert_eq!(
            transact(&mut client, 1, operation, mode).await.unwrap(),
            Err(ServiceError::Unavailable)
        );
        drop(client);
        assert_eq!(service.read(&mut [0]).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn slow_file_reservation_preserves_the_service_reply() {
        let (mut client, mut service) = tokio::io::duplex(4096);
        let operation = super::super::client::SessionServicesClient::authorized(
            ServiceOperation::UpdateFileOperations {
                operation: serde_json::json!(file_service::ExplorerSharedRequest::SetBusy(true)),
            },
            7,
        );
        let respond = async {
            read_payload(&mut service, MAX_SERVICE_FRAME_BYTES).await?;
            tokio::time::sleep(REQUEST_TIMEOUT + Duration::from_millis(100)).await;
            let reply = ServiceHostMessage::Reply(ServiceReply {
                id: 1,
                result: Ok(ServiceValue::Empty),
            });
            service
                .write_all(&encode_message(&reply, MAX_SERVICE_FRAME_BYTES)?)
                .await
        };
        let (received, ()) = tokio::try_join!(
            transact(&mut client, 1, operation, RequestMode::ReserveFiles),
            respond
        )
        .unwrap();
        assert_eq!(received, Ok(ServiceValue::Empty));
    }

    #[tokio::test]
    async fn silent_service_still_times_out() {
        let (mut client, _service) = tokio::io::duplex(4096);
        let error = tokio::time::timeout(
            Duration::from_secs(3),
            read_snapshot(&mut client, 1, &Shared::default()),
        )
        .await
        .expect("shared service request never timed out")
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn refresh_survives_a_newer_snapshot_until_consumed_but_never_crosses_login() {
        let shared = Shared::default();
        publish(&shared, snapshot(1, true));
        publish(&shared, snapshot(1, false));
        assert!(shared.system_refresh.swap(false, Ordering::AcqRel));
        publish(&shared, snapshot(1, true));
        publish(&shared, snapshot(2, false));
        assert!(!shared.system_refresh.load(Ordering::Acquire));
    }
}
