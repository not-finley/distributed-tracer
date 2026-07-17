export CARGO_TARGET_DIR="$HOME/.cargo/target-cache-fedora"
NUM_WORKERS=8

for ((i=1; i<=NUM_WORKERS; i++))
do
    WORKER_ID=fedora-$i cargo run -p worker &
done