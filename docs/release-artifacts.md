---
description: Choose the Linux binary or Lambda bootstrap for your architecture, verify its checksum and run the print shop from one FastRust API release.
---

# Use one release across environments

Choose one tag from [GitHub Releases](https://github.com/pclemente/fastrust-api/releases)
and use it in each environment. Each release contains the print-shop starter, CLI,
checksums, and OpenAPI contract for that version. Its native downloads target
Linux x86-64 and ARM64. When you change the example's handlers, build and
release your own application from that source.

| Asset | Contents |
| --- | --- |
| `fastrust-api-linux-ARCH.tar.gz` | `starter` (HTTP server) and `fastrust` (development CLI) |
| `fastrust-api-lambda-ARCH.zip` | One executable named `bootstrap` at the root of the ZIP |
| `fastrust-api-ARCH.sha256` | SHA-256 digests of both archives |

Both archives include the FastRust license and the notices for the embedded
Swagger UI and ReDoc viewers. Replace `ARCH` with `x86_64` or `aarch64`. The release workflow tests the
extracted server and CLI on the corresponding native Linux runner. It invokes
the extracted bootstrap with an API Gateway v2 event through the Lambda Runtime
API smoke test before uploading anything.

## Run the HTTP server

On Linux, select the release once and record its tag in your deployment
configuration. Use that exact value when promoting it to the next environment.
To try the latest release with GitHub CLI:

```sh
repo=pclemente/fastrust-api
tag=$(gh release view --repo "$repo" --json tagName --jq .tagName)
arch=$(uname -m)
gh release download "$tag" --repo "$repo" --pattern "*-$arch.*" --dir downloads
(cd downloads && sha256sum --check "fastrust-api-$arch.sha256")
tar -xzf "downloads/fastrust-api-linux-$arch.tar.gz"
./starter
```

Open [localhost:8000/docs](http://localhost:8000/docs). To bind a different
address, run `LISTEN_ADDR=127.0.0.1:8080 ./starter`. The `fastrust` executable
watches a Rust project during development: install a Rust toolchain and run
`./fastrust dev --package <package> --bin <binary>` inside that workspace.

## Deploy the ARM64 bootstrap with SAM

Use a checkout of the same release tag as the ZIP. The
[SAM template](../deploy/lambda/template.yaml) expects `arm64`,
`provided.al2023`, and a directory at `target/lambda/bootstrap/` containing
the executable. Choose the **aarch64** ZIP even when deploying from an x86-64
workstation. From the repository root:

```sh
repo=pclemente/fastrust-api
tag=$(git describe --tags --exact-match HEAD)
gh release download "$tag" --repo "$repo" --pattern '*-aarch64.*' --dir downloads-arm
(cd downloads-arm && sha256sum --check fastrust-api-aarch64.sha256)
mkdir -p target/lambda/bootstrap
unzip -o downloads-arm/fastrust-api-lambda-aarch64.zip -d target/lambda/bootstrap
test -x target/lambda/bootstrap/bootstrap
sam deploy --guided --template-file deploy/lambda/template.yaml
```

On macOS, use `shasum -a 256 -c` in place of `sha256sum --check`. SAM uploads
the extracted directory; placing the downloaded ZIP *inside* it would leave
Lambda without a top-level `bootstrap`. The sample HTTP API is public by
default. To remove the deployed resources, run `sam delete --stack-name <name>`
using the stack name chosen during deployment. See the [deployment guide](deployment.md)
for the runtime smoke test and instructions for building your own binary.
