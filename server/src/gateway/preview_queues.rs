use tokio::sync::{Mutex, MutexGuard, Notify, Semaphore, SemaphorePermit};

const USER_JOBS: usize = 16;

pub(super) struct PreviewQueues {
    pub(super) users: Semaphore,
    agents: Semaphore,
    agent_turn: Mutex<()>,
    users_idle: Notify,
    pub(super) conversions: Semaphore,
}

impl PreviewQueues {
    pub(super) const fn new() -> Self {
        Self {
            users: Semaphore::const_new(USER_JOBS),
            agents: Semaphore::const_new(4),
            agent_turn: Mutex::const_new(()),
            users_idle: Notify::const_new(),
            conversions: Semaphore::const_new(2),
        }
    }

    pub(super) fn admit(&self, agent: bool) -> Option<Job<'_>> {
        let queue = if agent { &self.agents } else { &self.users };
        Some(Job {
            queues: self,
            slot: Some(queue.try_acquire().ok()?),
            agent,
        })
    }
}

pub(super) struct Job<'a> {
    queues: &'a PreviewQueues,
    slot: Option<SemaphorePermit<'a>>,
    agent: bool,
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        drop(self.slot.take());
        if !self.agent && self.queues.users.available_permits() == USER_JOBS {
            self.queues.users_idle.notify_one();
        }
    }
}

pub(super) struct Conversion<'a> {
    _worker: SemaphorePermit<'a>,
    _turn: Option<MutexGuard<'a, ()>>,
    _job: Job<'a>,
}

impl<'a> Job<'a> {
    pub(super) async fn start(self) -> Option<Conversion<'a>> {
        let queues = self.queues;
        let turn = if self.agent {
            Some(queues.agent_turn.lock().await)
        } else {
            None
        };
        loop {
            if self.agent && queues.users.available_permits() != USER_JOBS {
                queues.users_idle.notified().await;
                continue;
            }
            let worker = queues.conversions.acquire().await.ok()?;
            // A user may have arrived while this agent was acquiring the worker.
            if self.agent && queues.users.available_permits() != USER_JOBS {
                continue;
            }
            return Some(Conversion {
                _worker: worker,
                _turn: turn,
                _job: self,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;

    #[tokio::test]
    async fn saturated_agents_leave_user_admission_and_one_worker_free() {
        let queues = PreviewQueues::new();
        let active = queues.admit(true).unwrap().start().await.unwrap();
        let mut waiting = Box::pin(queues.admit(true).unwrap().start());
        assert!(waiting.as_mut().now_or_never().is_none());
        let _third = queues.admit(true).unwrap();
        let _fourth = queues.admit(true).unwrap();
        assert!(queues.admit(true).is_none());
        let mut users: Vec<_> = (0..16).map(|_| queues.admit(false).unwrap()).collect();
        assert!(queues.admit(false).is_none());
        let user = users
            .pop()
            .unwrap()
            .start()
            .now_or_never()
            .unwrap()
            .unwrap();
        drop(active);
        assert!(waiting.as_mut().now_or_never().is_none());
        let second = users
            .pop()
            .unwrap()
            .start()
            .now_or_never()
            .unwrap()
            .unwrap();
        drop((user, second, users));
        assert!(waiting.now_or_never().unwrap().is_some());
    }

    #[tokio::test]
    async fn cancelling_waiters_releases_admission_and_wakes_the_next_agent() {
        let queues = PreviewQueues::new();
        let user = queues.admit(false).unwrap();
        let mut first = Box::pin(queues.admit(true).unwrap().start());
        let mut next = Box::pin(queues.admit(true).unwrap().start());
        assert!(first.as_mut().now_or_never().is_none());
        assert!(next.as_mut().now_or_never().is_none());
        drop(first);
        assert!(next.as_mut().now_or_never().is_none());
        drop(user);
        assert!(next.now_or_never().unwrap().is_some());
        assert_eq!(queues.agents.available_permits(), 4);
        assert_eq!(queues.users.available_permits(), USER_JOBS);
        assert_eq!(queues.conversions.available_permits(), 2);
    }
}
