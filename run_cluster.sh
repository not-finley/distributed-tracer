#!/bin/bash

# Default to 2 workers if no number is passed
NUM_WORKERS=${1:-2}

export CARGO_TARGET_DIR="$HOME/.cargo/target-cache"

echo "Starting coordinator..."
cargo run -p coordinator &
COORDINATOR_PID=$!

# Wait 2 seconds for the coordinator server to fully boot up
sleep 2

# Array to keep track of worker PIDs
WORKER_PIDS=()

echo "Launching $NUM_WORKERS worker processes..."
for ((i=1; i<=NUM_WORKERS; i++))
do
    echo "Starting Worker #$i..."
    # FIXED: Pass the loop index into the environment context of the process
    WORKER_ID=$i cargo run -p worker &
    WORKER_PIDS+=($!)
done

# Function to clean up all background processes if you press Ctrl+C
cleanup() {
    echo -e "\nShutting down cluster..."
    
    for pid in "${WORKER_PIDS[@]}"; do
        kill $pid 2>/dev/null
    done
    
    kill $COORDINATOR_PID 2>/dev/null
    exit 0
}

# Trap Ctrl+C (SIGINT) and call the cleanup function
trap cleanup SIGINT

echo "Cluster fully running with $NUM_WORKERS workers. Press Ctrl+C to stop everything."

# Keep the script alive so the trap stays active
wait