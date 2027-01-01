<h1 align="center" style="padding-top: 60px;padding-bottom: 40px;">
    <a href="https://electerm.org">
        <img src="https://github.com/electerm/electerm-resource/raw/master/static/images/electerm.png", alt="" />
    </a>
</h1>

[中文版](readme_cn.md)

# Electerm sync server rust

[![Build Status](https://github.com/electerm/electerm-sync-server-rust/actions/workflows/linux.yml/badge.svg)](https://github.com/electerm/electerm-sync-server-rust/actions)

A simple rust electerm data sync server.

## Use

```bash
git clone git@github.com:electerm/electerm-sync-server-rust.git
cd electerm-sync-server-rust

# create env file, then edit .env
cp sample.env .env

cargo run

# would show something like
# server running at http://127.0.0.1:7837

# in electerm sync settings, set custom sync server with:
# server url: http://127.0.0.1:7837
# Then you can use http://127.0.0.1:7837/api/sync as API Url in electerm custom sync

# JWT_SECRET: your JWT_SECRET in .env
# JWT_USER_NAME: one JWT_USER in .env
```

## Production Run

`cargo run` runs the server in debug mode. For production deployment:

```bash
# Build optimized release binary
cargo build --release

# Run the production binary
./target/release/electerm-sync-rust-server
```

## S3 storage (AWS S3 / RustFS)

The server stores one JSON object per user at `<S3_PREFIX>/<user_id>.json`.
Create the bucket first and give the server credentials `s3:GetObject` and
`s3:PutObject` access to that prefix. The server does not create buckets.

Copy `sample.env` to `.env` and configure:

| Variable | Meaning / default |
| --- | --- |
| `S3_BUCKET` | Required bucket name |
| `S3_ENDPOINT` | RustFS S3 API URL, e.g. `http://127.0.0.1:9000`; omit for AWS S3 |
| `S3_REGION` | Signing region; falls back to the AWS SDK region chain, then `us-east-1` |
| `S3_FORCE_PATH_STYLE` | `true` by default for RustFS; set `false` for virtual-host addressing |
| `S3_PREFIX` | Object prefix, default `electerm/`; empty means bucket root |
| `AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY` | RustFS or AWS credentials |
| `AWS_SESSION_TOKEN` | Optional temporary AWS credential token |

The AWS SDK also supports its default credential providers, including environment,
shared profiles and IAM roles. Omit explicit credentials when using an IAM role.
`JWT_SECRET` and `JWT_USERS` are required. Never use the sample secret in production.

Use the RustFS **S3 API port (9000)**, not the console port (9001).
The `/test` endpoint is a process health check; it does not probe S3.
`PUT /api/sync` overwrites the user's object, `GET` reads it, and `POST` tests JWT
authentication. Missing objects return 404; storage failures return 500.

Existing SQLite data is **not migrated automatically**. Before switching, export
each `user_data.data` value as JSON to `<S3_PREFIX>/<user_id>.json`, or keep a client
backup and upload it again through Electerm. `DATABASE_PATH` is no longer used.

## Docker

Compile the binary outside the image build, using Bookworm to match the runtime.
The container uses the host architecture (`amd64` or `arm64`):

```sh
docker run --rm -v "$PWD:/app" -w /app rust:1-bookworm \
  sh -c 'apt-get update && apt-get install -y --no-install-recommends cmake && sh bin/build-release'
docker build -t electerm-sync .
docker run -d --name electerm-sync --restart unless-stopped \
  --env-file .env -e HOST=0.0.0.0 -p 7837:7837 electerm-sync
```

Docker checks `GET /test` on the container's configured `PORT` every 30 seconds.
This checks that the HTTP server responds; it does not check S3 availability.
Use `docker inspect --format '{{.State.Health.Status}}' electerm-sync` to view its status.

The image runs as a non-root user and needs no local data volume. Within a container,
`S3_ENDPOINT` must be reachable from that container: use `http://rustfs:9000` for a
RustFS container on the same Docker network, or `http://host.docker.internal:9000`
for RustFS on the Docker Desktop host. `127.0.0.1` refers to the container itself.

## CI and image publishing

GitHub Actions runs formatting, Clippy, unit/API tests and an actual RustFS round
trip before compiling release binaries on native amd64/arm64 runners in Bookworm
containers. The binaries are uploaded as artifacts; Buildx only packages them into
runtime images and publishes them. Pull requests build `linux/amd64` without publishing.
Pushes to `main`, `master`, `release`, `test`, `v*` tags, and manual runs publish
`linux/amd64` and `linux/arm64` images to both `ghcr.io/<owner>/<repository>` and
`registry.cn-hangzhou.aliyuncs.com/zephyruse/electerm-sync-server-rust` with the same tags.
GHCR uses `GITHUB_TOKEN` (`packages: write`); no Docker Hub secret is required.
For Alibaba Cloud, configure these repository Actions secrets:

- `ALIYUN_REGISTRY_USERNAME`: the container registry login username.
- `ALIYUN_REGISTRY_PASSWORD`: the container registry login password.

Ensure the Alibaba Cloud repository exists and the account can push to it.
Both secrets are required for publishing; pull requests do not log in or push.

Branch builds receive branch and SHA tags. A release tag such as `v1.2.3` publishes
`1.2.3`, `1.2`, `latest` and a SHA tag; prereleases do not update `latest`.
Enable GitHub Actions and package publishing in repository/organization settings.
Change the package visibility to public if anonymous pulls are desired.

```sh
git tag v1.2.3
git push origin v1.2.3
docker pull ghcr.io/<owner>/<repository>:1.2.3
docker pull registry.cn-hangzhou.aliyuncs.com/zephyruse/electerm-sync-server-rust:1.2.3
```

## Test

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Run the optional real RustFS test against a disposable instance (it creates and
removes its own temporary bucket; the test credentials need bucket creation and
deletion permissions):

```sh
docker run --rm -d --name electerm-rustfs-test -p 127.0.0.1:19000:9000 \
  -e RUSTFS_ACCESS_KEY=electerm-test -e RUSTFS_SECRET_KEY=electerm-test-secret \
  rustfs/rustfs:latest /data
# Wait until http://127.0.0.1:19000/health/ready responds with HTTP 200.
AWS_ACCESS_KEY_ID=electerm-test AWS_SECRET_ACCESS_KEY=electerm-test-secret \
  RUSTFS_TEST_ENDPOINT=http://127.0.0.1:19000 \
  cargo test --locked --test rustfs -- --ignored
docker stop electerm-rustfs-test
```

## Write your own data store

Just take [src/file_store.rs](src/file_store.rs) as an example, write your own read/write method

## Sync server in other languages

[https://github.com/electerm/electerm/wiki/Custom-sync-server](https://github.com/electerm/electerm/wiki/Custom-sync-server)

## About electerm

electerm is an open-source terminal that supports SSH, SFTP, Telnet, serial connections, RDP, VNC, Spice, and FTP (Linux, Mac, Windows, Android, HarmonyOS, iOS).

<p>
  <a href="https://electerm.org/#windows"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/windows.svg" width="104" alt="Download for Windows"></a>
  <a href="https://electerm.org/#mac"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/mac.svg" width="104" alt="Download for macOS"></a>
  <a href="https://electerm.org/#linux"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/linux.svg" width="104" alt="Download for Linux"></a>
  <a href="https://electerm.org/#android"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/android.svg" width="104" alt="Download for Android"></a>
  <a href="https://electerm.org/#harmony"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/harmony.svg" width="104" alt="Download for HarmonyOS"></a>
  <a href="https://electerm.org/#ios"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/ios.svg" width="104" alt="Download for iOS"></a>
</p>

<p>
  <a href="https://electerm.org/#windows-win7">Windows&nbsp;7</a>&nbsp;·&nbsp;<a href="https://electerm.org/#mac">macOS&nbsp;10.15+</a>
  &emsp;
  <a href="https://electerm.org/#linux-x86_64_legacy">Ubuntu&nbsp;18.04</a>&nbsp;·&nbsp;<a href="https://electerm.org/#linux-x86_64_legacy">UOS</a>&nbsp;·&nbsp;<a href="https://electerm.org/#linux-x86_64_legacy">Kylin</a>
  &emsp;
  <a href="https://electerm.org/#linux-loong64">LoongArch</a>&nbsp;·&nbsp;<a href="https://electerm.org/#linux-riscv64">RISC&#8209;V</a>&nbsp;·&nbsp;<a href="https://electerm.org/#linux-ppc64le">PowerPC</a>
</p>

<p>
  <a href="https://electerm.org">Home</a> ·
  <a href="https://docs.electerm.org">Docs</a> ·
  <a href="https://theme.electerm.org">Theme</a> ·
  <a href="https://github.com/electerm/electerm-web-docker">Docker</a> ·
  <a href="https://demo.electerm.org">Demo</a> ·
  <a href="https://www.microsoft.com/store/apps/9NCN7272GTFF">Microsoft&nbsp;Store</a> ·
  <a href="https://apps.apple.com/us/app/electerm/id6792971552">App&nbsp;Store</a> ·
  <a href="https://play.google.com/store/apps/details?id=org.electerm.electerm">Google&nbsp;Play</a> ·
  <a href="https://appgallery.huawei.com/app/detail?id=org.electerm.electerm">AppGallery</a> ·
  <a href="https://snapcraft.io/electerm">Snap&nbsp;Store</a>
  <br>
  <a href="https://repos.electerm.org/deb">deb&nbsp;repo</a> ·
  <a href="https://repos.electerm.org/rpm">rpm&nbsp;repo</a> ·
  <a href="https://github.com/electerm/electerm-android">Android</a> ·
  <a href="https://github.com/electerm/electerm-harmony">HarmonyOS</a>
</p>

<div>🌐 <strong><a href="https://cloud.electerm.org">electerm online</a></strong> — Public free online electerm app</div>
<div>🤖 <strong><a href="https://ai.electerm.org">electerm AI</a></strong> — Free AI for electerm users</div>
<div>💻 <strong><a href="https://github.com/electerm/electerm-web">electerm-web</a></strong> — Web app version running in browser (including mobile device)</div>

## License

MIT
