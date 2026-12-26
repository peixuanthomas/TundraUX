#[cfg(unix)]
use interprocess::local_socket::ListenerOptions;
use interprocess::local_socket::tokio::{Stream, prelude::*};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf, ReadHalf, WriteHalf};

pub struct AsyncLocalListener(interprocess::local_socket::tokio::Listener);

impl AsyncLocalListener {
    pub fn bind(endpoint: &str) -> io::Result<Self> {
        #[cfg(unix)]
        let listener = {
            use std::os::unix::fs::PermissionsExt;
            let listener = ListenerOptions::new()
                .name(super::name(endpoint)?)
                .create_tokio()?;
            std::fs::set_permissions(endpoint, std::fs::Permissions::from_mode(0o600))?;
            listener
        };
        #[cfg(windows)]
        let listener = {
            use interprocess::os::windows::named_pipe::PipeListenerOptions;
            let listener = PipeListenerOptions::new()
                .path(format!(r"\\.\pipe\{endpoint}"))
                .accept_remote(false)
                .input_buffer_size_hint(1024 * 1024)
                .output_buffer_size_hint(1024 * 1024)
                .security_descriptor(Some(super::windows::descriptor()?))
                .create_tokio_duplex::<interprocess::os::windows::named_pipe::pipe_mode::Bytes>()?;
            interprocess::local_socket::tokio::Listener::NamedPipe(listener.into())
        };
        Ok(Self(listener))
    }

    pub async fn accept(&self) -> io::Result<AsyncLocalConnection> {
        let stream = self.0.accept().await?;
        check_user(&stream)?;
        Ok(AsyncLocalConnection(AsyncLocalStream(stream)))
    }
}

pub struct AsyncLocalConnection(AsyncLocalStream);

pub struct AsyncLocalStream(Stream);

impl AsyncRead for AsyncLocalStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().0).poll_read(cx, bytes)
    }
}

impl AsyncWrite for AsyncLocalStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().0).poll_write(cx, bytes)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().0).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().0).poll_shutdown(cx)
    }
}

#[cfg(windows)]
impl Drop for AsyncLocalStream {
    fn drop(&mut self) {
        let Stream::NamedPipe(pipe) = &self.0;
        // A stopped peer must not leave interprocess's linger pool waiting on unread bytes.
        pipe.inner().assume_flushed();
    }
}

impl AsyncLocalConnection {
    pub async fn connect(endpoint: &str, expected_pid: u32) -> io::Result<Self> {
        #[cfg(unix)]
        let name = super::name(endpoint)?;
        #[cfg(windows)]
        let name = {
            if endpoint.is_empty()
                || endpoint.len() > 120
                || !endpoint
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            endpoint.to_ns_name::<interprocess::local_socket::GenericNamespaced>()?
        };
        let stream = Stream::connect(name).await?;
        check_user(&stream)?;
        let connection = Self(AsyncLocalStream(stream));
        if connection.peer_pid()? != expected_pid {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(connection)
    }

    pub fn peer_pid(&self) -> io::Result<u32> {
        #[cfg(not(target_os = "macos"))]
        return self
            .0
            .0
            .peer_creds()?
            .pid()
            .map(|pid| pid as u32)
            .ok_or_else(|| io::ErrorKind::PermissionDenied.into());
        #[cfg(target_os = "macos")]
        {
            use std::os::fd::AsRawFd;
            let Stream::UdSocket(stream) = &self.0.0;
            let mut pid: libc::pid_t = 0;
            let mut len = size_of_val(&pid) as libc::socklen_t;
            // SAFETY: the descriptor and initialized output buffers remain valid for this call.
            if unsafe {
                libc::getsockopt(
                    stream.inner().as_raw_fd(),
                    0,
                    libc::LOCAL_PEERPID,
                    (&mut pid as *mut libc::pid_t).cast(),
                    &mut len,
                )
            } != 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(pid as u32)
        }
    }

    #[cfg(target_os = "linux")]
    pub fn peer_process(&self) -> io::Result<std::os::fd::OwnedFd> {
        use std::os::fd::AsRawFd;
        let Stream::UdSocket(stream) = &self.0.0;
        super::peer_process(stream.inner().as_raw_fd(), || self.peer_pid())
    }

    pub fn split(self) -> (ReadHalf<AsyncLocalStream>, WriteHalf<AsyncLocalStream>) {
        tokio::io::split(self.0)
    }

    pub fn into_inner(self) -> AsyncLocalStream {
        self.0
    }

    pub fn from_inner(stream: AsyncLocalStream) -> Self {
        Self(stream)
    }
}

fn check_user(stream: &Stream) -> io::Result<()> {
    #[cfg(unix)]
    {
        // SAFETY: geteuid has no preconditions.
        if stream.peer_creds()?.euid() != Some(unsafe { libc::geteuid() }) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        use std::os::fd::AsRawFd;
        let Stream::UdSocket(stream) = stream;
        let bytes: libc::c_int = 1024 * 1024;
        for option in [libc::SO_SNDBUF, libc::SO_RCVBUF] {
            // SAFETY: the live socket descriptor and integer buffer remain valid for the call.
            unsafe {
                libc::setsockopt(
                    stream.inner().as_raw_fd(),
                    libc::SOL_SOCKET,
                    option,
                    (&raw const bytes).cast(),
                    size_of_val(&bytes) as libc::socklen_t,
                );
            }
        }
    }
    #[cfg(windows)]
    let _ = stream;
    Ok(())
}
