# Deploy the print shop API

Both binaries call [the same router](../examples/starter/src/lib.rs).
The HTTP binary binds a socket and drains active connections on SIGTERM. The
Lambda binary starts the AWS Runtime API client and receives API Gateway v2
events. Neither pulls a database driver into the framework.

## Kubernetes

Build the image and run it in a local [kind](https://kind.sigs.k8s.io/) cluster. These commands use a separate kubeconfig so the local test does not change the current context in your usual configuration.

```sh
docker build -t fastrust-api:local .
export KUBECONFIG="$(mktemp -d)/kubeconfig"
kind create cluster --name fastrust --kubeconfig "$KUBECONFIG"
kind load docker-image fastrust-api:local --name fastrust
kubectl --context kind-fastrust apply -f deploy/kubernetes/app.yaml
kubectl --context kind-fastrust rollout status deployment/fastrust-api --timeout=120s
kubectl --context kind-fastrust port-forward service/fastrust-api 8000:80
```

Visit `http://localhost:8000/docs`, or send a request through the Service from another terminal:

```sh
curl -fsS -H 'Content-Type: application/json' -d '{"copies":3}' http://localhost:8000/quotes
# {"total_cents":1350,"currency":"EUR"}
```

The [manifest](../deploy/kubernetes/app.yaml) starts two replicas with readiness and liveness probes. A rolling update waits for a replacement to become ready before removing an old pod. The scratch image runs the binary as UID 65532 with a read-only filesystem and no shell. After testing, stop port-forwarding and run `kind delete cluster --name fastrust` in the shell with the temporary kubeconfig.

For a real cluster, push your own image to a registry, replace the local image tag with its digest and size the CPU and memory budgets against your workload. The starter needs no volumes. A SQLite file inside a pod is unsuitable for shared persistent state; use an external database for a replicated service. For TLS clients, include the CA roots your chosen TLS library requires.

## AWS Lambda

To deploy a prebuilt ARM64 bootstrap, follow the [release archive instructions](release-artifacts.md).

Build for the architecture and runtime in the
[SAM template](../deploy/lambda/template.yaml). Install
[Cargo Lambda](https://www.cargo-lambda.info/guide/installation.html) and the
[AWS SAM CLI](https://docs.aws.amazon.com/serverless-application-model/latest/developerguide/install-sam-cli.html).

```sh
cargo lambda build --release --arm64 --package fastrust-starter --features lambda --bin bootstrap
sam deploy --guided --template-file deploy/lambda/template.yaml
```

SAM prints the API Gateway HTTP API URL. Append `/docs` to browse it. The
template uses a native `provided.al2023` runtime. AWS credentials and a target
account are needed for deployment; the sample HTTP API is public unless you
configure an authorizer. The platform permits requests to be frozen after a
response, so await necessary work or enqueue it durably before returning.

To verify the native bootstrap **without an AWS account**:

```sh
cargo build --locked -p fastrust-starter --features lambda --bin bootstrap
python3 scripts/smoke-lambda.py
```

The script starts a local Runtime API, delivers a real API Gateway v2 event to
the compiled binary, and checks the posted response. It does not measure cold
start or exercise AWS IAM, API Gateway authorizers, or networking.

## Keeping the binary small

The default `docs-ui` feature embeds both documentation viewers. Disable it
with `default-features = false` on the framework dependency, or run
`cargo build --release -p fastrust-starter --no-default-features --bin starter`.
The JSON contract still works. Multipart, WebSockets, streaming JSON Lines and
extra model types are separate framework features. The watcher is a separate
binary. See [the measured starter workload](performance.md) for a local
artifact size and throughput comparison.

## Workers and scaling

A Tokio multithread runtime schedules async tasks inside one process. It is
not a Uvicorn worker manager. Size concurrency to your CPU budget and your
database connection pool, then scale replicas for independent processes.
Use readiness and graceful drain when rolling out a new binary. At an HTTPS
ingress, trust forwarding metadata only from proxies you control.
