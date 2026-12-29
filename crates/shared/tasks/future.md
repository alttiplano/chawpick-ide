# Shared background tasks

Keep file operations in the project engine initially. Once the explorer works,
review Radar, Notes and Updates for common needs. Introduce `app-tasks` only
when [two independent callers](../README.md) can use the same small, tested API.

Share bounded queues, concurrency limits, priorities and cooperative cancellation
where needed. Keep execution independent of egui. Each feature owns its requests,
results and policy for handling late replies.

CLI agents and terminals own their processes, streams and shutdown. They may
delegate short jobs, but waiting for a session to exit must never occupy a
shared worker. Keep continuous monitoring and file watching with their owners.
