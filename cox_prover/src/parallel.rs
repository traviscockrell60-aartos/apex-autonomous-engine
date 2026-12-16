use std::thread;

pub fn parallel_map_reduce<T, R, F, M>(data: &[T], chunk_fn: F, merge_fn: M, init: R) -> R
where
    T: Sync,
    R: Send + Clone,
    F: Fn(&[T]) -> R + Sync,
    M: Fn(R, R) -> R,
{
    let n_threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    if data.len() < n_threads * 2 {
        return chunk_fn(data);
    }
    let chunk_size = data.len().div_ceil(n_threads);

    thread::scope(|s| {
        let handles: Vec<_> = data
            .chunks(chunk_size)
            .map(|chunk| s.spawn(|| chunk_fn(chunk)))
            .collect();

        let mut acc = init;
        for h in handles {
            acc = merge_fn(acc, h.join().unwrap());
        }
        acc
    })
}
