use jiff::Timestamp;
use silent::prelude::*;
use std::sync::Arc;

fn main() {
    logger::fmt().with_max_level(Level::INFO).init();
    let route = Route::new("").get(|req: Request| async move {
        let process_time = Timestamp::now() + std::time::Duration::from_secs(5);
        let task = Task::create_with_action_async(
            "task_id".to_string(),
            process_time.into(),
            "task description".to_string(),
            Arc::new(|| {
                Box::pin(async {
                    info!("task run: {:?}", Timestamp::now());
                    Ok(())
                })
            }),
        );
        req.scheduler()?.lock().await.add_task(task)?;
        Ok("hello world")
    });
    Server::new().run(route);
}
