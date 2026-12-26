<h1 align="center" style="padding-top: 60px;padding-bottom: 40px;">
    <a href="https://electerm.org">
        <img src="https://github.com/electerm/electerm-resource/raw/master/static/images/electerm.png", alt="" />
    </a>
</h1>

[English](README.md)

# Electerm 同步服务器 Rust 版

[![Build Status](https://github.com/electerm/electerm-sync-server-rust/actions/workflows/linux.yml/badge.svg)](https://github.com/electerm/electerm-sync-server-rust/actions)

一个简单的 Rust Electerm 数据同步服务器。

## 使用

```bash
git clone git@github.com:electerm/electerm-sync-server-rust.git
cd electerm-sync-server-rust

# 创建环境文件，然后编辑 .env
cp sample.env .env

cargo run

# 会显示类似内容
# server running at http://127.0.0.1:7837

# 在 electerm 同步设置中，设置自定义同步服务器：
# 服务器 URL: http://127.0.0.1:7837
# 然后你可以在 electerm 自定义同步中使用 http://127.0.0.1:7837/api/sync 作为 API URL

# JWT_SECRET: .env 中的 JWT_SECRET
# JWT_USER_NAME: .env 中的一个 JWT_USER
```

## 生产运行

`cargo run` 以调试模式运行服务器。对于生产部署：

```bash
# 构建优化的发布二进制文件
cargo build --release

# 运行生产二进制文件
./target/release/electerm-sync-rust-server
```

## S3 存储（兼容 AWS S3 / RustFS）

每个用户的数据保存为 `<S3_PREFIX>/<user_id>.json` 对象。请预先创建桶，
并授予服务账号该前缀下的 `s3:GetObject` 和 `s3:PutObject` 权限；服务不会自动创建桶。
复制 `sample.env` 为 `.env` 后配置：

| 环境变量 | 说明 / 默认值 |
| --- | --- |
| `S3_BUCKET` | 必填，桶名 |
| `S3_ENDPOINT` | RustFS S3 API 地址，如 `http://127.0.0.1:9000`；AWS S3 可省略 |
| `S3_REGION` | 签名区域，回退到 AWS SDK 默认区域配置，再回退到 `us-east-1` |
| `S3_FORCE_PATH_STYLE` | 默认 `true`，兼容 RustFS；虚拟主机寻址设为 `false` |
| `S3_PREFIX` | 默认 `electerm/`；留空则保存在桶根目录 |
| `AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY` | RustFS 或 AWS 的访问凭据 |
| `AWS_SESSION_TOKEN` | 可选，AWS 临时凭据的令牌 |

也支持 AWS SDK 默认凭据链（环境变量、共享配置、IAM 角色等）；使用 IAM 角色时
省略显式凭据。`JWT_SECRET` 和 `JWT_USERS` 必填，生产环境必须替换示例密钥。
RustFS 请填写 **S3 API 端口 9000**，而非控制台端口 9001。

`PUT /api/sync` 覆盖当前用户对象，`GET` 读取，`POST` 验证 JWT；对象不存在返回 404，
存储错误返回 500。`/test` 仅检查服务进程，不检查 S3 可用性。

原 SQLite 数据**不会自动迁移**。切换前，将 `user_data.data` 中每个用户的 JSON 上传到
`<S3_PREFIX>/<user_id>.json`，或备份客户端数据后通过 Electerm 重新上传。
`DATABASE_PATH` 不再使用。

## Docker 部署

先在镜像构建之外编译二进制，使用 Bookworm 保持与运行镜像的系统库兼容。
编译容器使用宿主机架构（`amd64` 或 `arm64`）：

```sh
docker run --rm -v "$PWD:/app" -w /app rust:1-bookworm \
  sh -c 'apt-get update && apt-get install -y --no-install-recommends cmake && sh bin/build-release'
docker build -t electerm-sync .
docker run -d --name electerm-sync --restart unless-stopped \
  --env-file .env -e HOST=0.0.0.0 -p 7837:7837 electerm-sync
```

镜像以非 root 用户运行，无需本地数据卷。容器内的 `S3_ENDPOINT` 必须能从容器访问：
同一 Docker 网络中的 RustFS 可用 `http://rustfs:9000`，Docker Desktop 宿主机上的
RustFS 可用 `http://host.docker.internal:9000`。`127.0.0.1` 指向容器自身。

## CI 与镜像发布

GitHub Actions 先检查格式、Clippy、单元/API 测试和真实 RustFS 读写，再在 amd64、arm64
原生 runner 的 Bookworm 容器中编译并上传二进制产物。Buildx 只打包运行镜像和发布，不编译 Rust。
PR 只构建 `linux/amd64` 验证；推送 `main`、`master`、`release`、`test` 分支、
`v*` 标签或手动运行时，发布 `linux/amd64` 和 `linux/arm64` 镜像至
`ghcr.io/<owner>/<repository>` 和
`registry.cn-hangzhou.aliyuncs.com/zephyruse/electerm-sync-server-rust`，两个仓库使用相同标签。
GHCR 使用自带的 `GITHUB_TOKEN` 和 `packages: write` 权限，无需 Docker Hub 密钥。
仓库/组织设置需要允许 Actions 发布包，匿名拉取需将包改为公开。
阿里云推送需要在 GitHub 仓库的 Actions secrets 中配置：

- `ALIYUN_REGISTRY_USERNAME`：容器镜像仓库登录用户名。
- `ALIYUN_REGISTRY_PASSWORD`：容器镜像仓库登录密码。

请确保阿里云镜像仓库已创建，且该账号具有推送权限。发布时必须配置这两个 secret；PR 不登录或推送镜像。

分支构建生成分支名和 SHA 标签。`v1.2.3` 生成 `1.2.3`、`1.2`、`latest` 和 SHA 标签；
预发布版本不更新 `latest`。

```sh
git tag v1.2.3
git push origin v1.2.3
docker pull ghcr.io/<owner>/<repository>:1.2.3
docker pull registry.cn-hangzhou.aliyuncs.com/zephyruse/electerm-sync-server-rust:1.2.3
```

## 测试

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

真实 RustFS 集成测试使用临时桶，测试凭据需具备创建和删除桶的权限：

```sh
docker run --rm -d --name electerm-rustfs-test -p 127.0.0.1:19000:9000 \
  -e RUSTFS_ACCESS_KEY=electerm-test -e RUSTFS_SECRET_KEY=electerm-test-secret \
  rustfs/rustfs:latest /data
# 等待 http://127.0.0.1:19000/health/ready 返回 HTTP 200。
AWS_ACCESS_KEY_ID=electerm-test AWS_SECRET_ACCESS_KEY=electerm-test-secret \
  RUSTFS_TEST_ENDPOINT=http://127.0.0.1:19000 \
  cargo test --locked --test rustfs -- --ignored
docker stop electerm-rustfs-test
```

## 编写自己的数据存储

只需以 [src/file_store.rs](src/file_store.rs) 为例，编写自己的读写方法

## 其他语言的同步服务器

[https://github.com/electerm/electerm/wiki/Custom-sync-server](https://github.com/electerm/electerm/wiki/Custom-sync-server)

## 关于 electerm

electerm 是一款开源终端，支持 SSH、SFTP、Telnet、串口、RDP、VNC、Spice 和 FTP (Linux, Mac, Windows, Android, HarmonyOS, iOS)。

<p>
  <a href="https://electerm.org/zh-cn/#windows"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/windows.svg" width="104" alt="下载 Windows 版"></a>
  <a href="https://electerm.org/zh-cn/#mac"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/mac.svg" width="104" alt="下载 macOS 版"></a>
  <a href="https://electerm.org/zh-cn/#linux"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/linux.svg" width="104" alt="下载 Linux 版"></a>
  <a href="https://electerm.org/zh-cn/#android"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/android.svg" width="104" alt="下载 Android 版"></a>
  <a href="https://electerm.org/zh-cn/#harmony"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/harmony.svg" width="104" alt="下载 HarmonyOS 版"></a>
  <a href="https://electerm.org/zh-cn/#ios"><img src="https://raw.githubusercontent.com/electerm/electerm-resource/master/static/icons/ios.svg" width="104" alt="下载 iOS 版"></a>
</p>

<p>
  <a href="https://electerm.org/zh-cn/#windows-win7">Windows&nbsp;7</a>&nbsp;·&nbsp;<a href="https://electerm.org/zh-cn/#mac">macOS&nbsp;10.15+</a>
  &emsp;
  <a href="https://electerm.org/zh-cn/#linux-x86_64_legacy">Ubuntu&nbsp;18.04</a>&nbsp;·&nbsp;<a href="https://electerm.org/zh-cn/#linux-x86_64_legacy">UOS</a>&nbsp;·&nbsp;<a href="https://electerm.org/zh-cn/#linux-x86_64_legacy">麒&#8288;麟</a>
  &emsp;
  <a href="https://electerm.org/zh-cn/#linux-loong64">龙&#8288;芯</a>&nbsp;·&nbsp;<a href="https://electerm.org/zh-cn/#linux-riscv64">RISC&#8209;V</a>&nbsp;·&nbsp;<a href="https://electerm.org/zh-cn/#linux-ppc64le">PowerPC</a>
</p>

<p>
  <a href="https://electerm.org">主页</a> ·
  <a href="https://docs.electerm.org">文档</a> ·
  <a href="https://theme.electerm.org">主题</a> ·
  <a href="https://github.com/electerm/electerm-web-docker">Docker</a> ·
  <a href="https://demo.electerm.org">在线演示</a> ·
  <a href="https://www.microsoft.com/store/apps/9NCN7272GTFF">微软商店</a> ·
  <a href="https://apps.apple.com/us/app/electerm/id6792971552">App&nbsp;Store</a> ·
  <a href="https://play.google.com/store/apps/details?id=org.electerm.electerm">Google&nbsp;Play</a> ·
  <a href="https://appgallery.huawei.com/app/detail?id=org.electerm.electerm">华&#8288;为&#8288;应&#8288;用&#8288;市&#8288;场</a> ·
  <a href="https://snapcraft.io/electerm">Snap&nbsp;商店</a>
  <br>
  <a href="https://repos.electerm.org/deb">deb&nbsp;仓库</a> ·
  <a href="https://repos.electerm.org/rpm">rpm&nbsp;仓库</a> ·
  <a href="https://github.com/electerm/electerm-android">Android</a> ·
  <a href="https://github.com/electerm/electerm-harmony">鸿蒙</a>
</p>

<div>🌐 <strong><a href="https://cloud.electerm.org">electerm 在线版</a></strong> — 公共免费在线 electerm 应用</div>
<div>🤖 <strong><a href="https://ai.electerm.org">electerm AI</a></strong> — 免费为 electerm 用户提供 AI</div>
<div>💻 <strong><a href="https://github.com/electerm/electerm-web">electerm-web</a></strong> — 运行于浏览器(支持移动设备)的 web app 版本</div>

## 许可证

MIT

