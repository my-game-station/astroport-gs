#include "graphics/host_gpu/renderer/pipeline/pipelineCompileQueue.h"
#include "graphics/host_gpu/renderer/pipeline/pipelineReplaySchedule.h"

#include <array>
#include <atomic>
#include <barrier>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <deque>
#include <functional>
#include <future>
#include <mutex>
#include <stdexcept>
#include <thread>
#include <vector>

namespace {

using Libs::Graphics::PipelineReplaySchedule;
using namespace std::chrono_literals;

bool Eventually(const std::function<bool()>& reached) {
	const auto deadline = std::chrono::steady_clock::now() + 10s;
	while (!reached()) {
		if (std::chrono::steady_clock::now() > deadline) return false;
		std::this_thread::sleep_for(1ms);
	}
	return true;
}

// Holds its callers until `count` of them are inside together; false when they never are.
class Meeting {
public:
	explicit Meeting(int count): m_missing(count) {}
	bool Join() {
		std::unique_lock lock(m_mutex);
		if (--m_missing <= 0) m_met.notify_all();
		const bool met = m_met.wait_for(lock, 10s, [this] { return m_missing <= 0; });
		m_missing = 0; // after a failure nobody waits again
		return met;
	}

private:
	std::mutex              m_mutex;
	std::condition_variable m_met;
	int                     m_missing;
};

// The pipeline replay's schedule (pipelineReplaySchedule.h): 0 when it passes, else a failure code.
int TestReplaySchedule() {
	// One worker, everything published: the records in order (KYTY_PIPELINE_JOURNAL_EARLY=0).
	{
		PipelineReplaySchedule schedule;
		std::vector<uint32_t>  built;
		schedule.Fill(5);
		schedule.Run([] { return PipelineReplaySchedule::Progress {0, true}; },
		             [&](uint32_t record, bool can_defer) {
			             if (!can_defer) built.push_back(record);
			             return true;
		             });
		if (built != std::vector<uint32_t> {0, 1, 2, 3, 4} || schedule.Waiting() != 0) return 40;
	}
	// One worker, only 1 and 4 published until each record was tried: the others follow in order.
	{
		PipelineReplaySchedule schedule(1ms);
		std::vector<uint32_t>  built;
		uint32_t               tries = 0;
		schedule.Fill(6);
		schedule.Run([&] { return PipelineReplaySchedule::Progress {tries >= 6 ? 1u : 0u, false}; },
		             [&](uint32_t record, bool) {
			             if (++tries <= 6 && record != 1 && record != 4) return false;
			             built.push_back(record);
			             return true;
		             });
		if (built != std::vector<uint32_t> {1, 4, 0, 2, 3, 5}) return 41;
	}
	// Four workers, modules published late: 0..7 while the shader replay runs, the rest at its end.
	{
		constexpr uint32_t                  Records = 40, Early = 8, Workers = 4;
		PipelineReplaySchedule              schedule(1ms);
		std::array<std::atomic<int>, Records> tries {}, built {};
		std::atomic<uint32_t>               published {0}, total {0}, left {0};
		std::atomic<bool>                   finished {false}, met {true};
		Meeting                             early_meeting(Workers), last_meeting(Workers);
		schedule.Fill(Records);
		std::vector<std::thread> workers;
		for (uint32_t i = 0; i < Workers; i++) {
			workers.emplace_back([&] {
				schedule.Run([&] { return PipelineReplaySchedule::Progress {published, finished}; },
				             [&](uint32_t record, bool can_defer) {
					             ++tries[record];
					             if (can_defer && record >= published) return false;
					             // Passes only when every worker is building at the same time.
					             if (!(record < Early ? early_meeting : last_meeting).Join()) met = false;
					             ++built[record];
					             ++total;
					             return true;
				             });
				++left;
			});
		}
		int        failure   = 0;
		const auto all_tried = [&] {
			for (const auto& count: tries) if (count == 0) return false;
			return true;
		};
		if (!Eventually(all_tried)) failure = 42;
		std::this_thread::sleep_for(20ms); // many periods with nothing to build
		if (total != 0 || left != 0) failure = 43;
		published = Early;
		if (!Eventually([&] { return total == Early; })) failure = 44;
		std::this_thread::sleep_for(20ms);
		if (left != 0) failure = 45;
		finished = true;
		for (auto& worker: workers) worker.join();
		if (!met) failure = 46;
		for (const auto& count: built) if (count != 1) failure = 47;
		if (failure != 0) return failure;
	}
	// A worker with nothing to take stays while another's record can still come back.
	{
		PipelineReplaySchedule schedule(1ms);
		std::atomic<bool>      trying {false}, release {false}, finished {false};
		std::atomic<int>       left {0}, built {0};
		schedule.Fill(1);
		const auto work = [&] {
			schedule.Run([&] { return PipelineReplaySchedule::Progress {0, finished}; },
			             [&](uint32_t, bool can_defer) {
				             trying = true;
				             while (!release) std::this_thread::sleep_for(1ms);
				             if (can_defer) return false;
				             ++built;
				             return true;
			             });
			++left;
		};
		std::thread first(work), second(work);
		const bool  tried = Eventually([&] { return trying.load(); });
		std::this_thread::sleep_for(20ms);
		const bool stayed = left == 0;
		release  = true;
		finished = true;
		first.join();
		second.join();
		if (!tried || !stayed || built != 1) return 48;
	}
	// Stop ends a wait that would last an hour, and nothing is lost.
	{
		PipelineReplaySchedule schedule(1h);
		std::atomic<int>       tries {0};
		schedule.Fill(3);
		std::vector<std::thread> workers;
		for (int i = 0; i < 3; i++) {
			workers.emplace_back([&] {
				schedule.Run([] { return PipelineReplaySchedule::Progress {}; },
				             [&](uint32_t, bool) { ++tries; return false; });
			});
		}
		const bool tried = Eventually([&] { return tries == 3; });
		std::this_thread::sleep_for(20ms); // the workers are waiting
		const auto begin = std::chrono::steady_clock::now();
		schedule.Stop();
		for (auto& worker: workers) worker.join();
		if (!tried || std::chrono::steady_clock::now() - begin > 1s) return 49;
		if (tries != 3 || schedule.Waiting() != 3) return 50;
	}
	return 0;
}

} // namespace

int main() {
	using Libs::Graphics::PipelineCompileQueue;
	using Libs::Graphics::ReplayThreadsFor;
	// Both workers must enter before either can finish: verifies actual parallel compilation.
	std::barrier ready(3);
	std::promise<void> release;
	auto gate = release.get_future().share();
	std::atomic<int> completed {0};
	PipelineCompileQueue queue(2, 2);
	for (int i = 0; i < 2; ++i) {
		if (!queue.Submit([&] { ready.arrive_and_wait(); gate.wait(); ++completed; })) return 1;
	}
	ready.arrive_and_wait();
	if (queue.Submit([] {})) return 2; // Bound includes the running tasks.
	release.set_value();
	queue.Stop();
	if (completed != 2 || queue.Submit([] {})) return 3;
	queue.Stop(); // Idempotent shutdown.

	std::promise<void> entered, unblock;
	auto unblocked = unblock.get_future().share();
	std::vector<int> order;
	PipelineCompileQueue priority(1, 8);
	priority.Submit([&] { entered.set_value(); unblocked.wait(); });
	entered.get_future().wait();
	priority.Submit([&] { order.push_back(1); }, 1);
	priority.Submit([&] { order.push_back(2); }, 2);
	priority.Submit([&] { order.push_back(3); }, 3);
	priority.Promote(3);
	unblock.set_value();
	priority.Stop();
	if (order != std::vector<int> {3, 1, 2}) return 8;

	// Urgent work (a dispatch waits for it) goes first and is accepted past the limit.
	std::promise<void> entered2, unblock2;
	auto unblocked2 = unblock2.get_future().share();
	std::vector<int> urgent_order;
	PipelineCompileQueue urgent(1, 2);
	urgent.Submit([&] { entered2.set_value(); unblocked2.wait(); });
	entered2.get_future().wait();
	if (!urgent.Submit([&] { urgent_order.push_back(1); }, 1)) return 9;
	if (urgent.Submit([&] { urgent_order.push_back(2); }, 2)) return 10; // full
	if (!urgent.Submit([&] { urgent_order.push_back(3); }, 3, true)) return 11;
	unblock2.set_value();
	urgent.Stop();
	if (urgent_order != std::vector<int> {3, 1}) return 12;

	// Shutdown drains queued work, including an exception published through packaged_task.
	std::atomic<int> drained {0};
	auto failure = std::make_shared<std::packaged_task<void()>>([] { throw std::runtime_error("driver failure"); });
	auto result = failure->get_future();
	{
		PipelineCompileQueue draining(1, 64);
		if (!draining.Submit([failure] { (*failure)(); })) return 4;
		for (int i = 0; i < 32; ++i) if (!draining.Submit([&] { ++drained; })) return 5;
	}
	if (drained != 32) return 6;
	try { result.get(); return 7; } catch (const std::runtime_error&) {}

	// KYTY_PIPELINE_SKIP_ORDER: worker 0 takes the oldest task, the others the most recently asked
	// (the latest submitted among equal stamps); a task no draw asked for in stale_ms only goes to a
	// background worker, or to any while the caller is stalled.
	{
		using Task = PipelineCompileQueue::Task;
		PipelineCompileQueue::Ordering ordering;
		ordering.recent_first       = true;
		ordering.background_workers = 1;
		ordering.stale_ms           = 2000;
		std::deque<Task> tasks;
		tasks.push_back({1, {}, 1000});
		tasks.push_back({2, {}, 5000});
		tasks.push_back({3, {}, 5000});
		tasks.push_back({4, {}, 3000});
		const auto pick = [&](size_t worker, uint64_t now, uint64_t stalled = 0) {
			const auto index = PipelineCompileQueue::PickOrdered(tasks, worker, now, stalled, ordering);
			return index.has_value() ? tasks[*index].ticket : 0u;
		};
		if (pick(0, 5100) != 1) return 29;  // worker 0: the oldest, a background worker
		if (pick(1, 5100) != 3) return 30; // the most recently asked, the later of two
		if (pick(1, 8000) != 0) return 31; // stale: not for a foreground worker
		if (pick(1, 8000, 8400) != 3) return 32; // stalled: any worker helps
		if (pick(0, 8000) != 1) return 33; // a background worker takes stale work
		if (PipelineCompileQueue::PickOrdered({}, 1, 0, 0, ordering).has_value()) return 34;
	}
	// With the ordering, every accepted task still runs, and Stop drains the queue.
	{
		PipelineCompileQueue::Ordering ordering;
		ordering.recent_first = true;
		std::atomic<int> ran {0};
		{
			PipelineCompileQueue ordered(3, 64, {}, ordering);
			for (uint64_t i = 1; i <= 32; ++i) {
				if (!ordered.Submit([&] { ++ran; }, i)) return 35;
			}
			ordered.Promote(7);
			ordered.NoteStall();
		}
		if (ran != 32) return 36;
	}
	for (uint32_t cpu = 1; cpu <= 64; ++cpu) {
		const auto replay = ReplayThreadsFor(cpu);
		if (replay.shaders == 0 || replay.pipelines == 0 || replay.compute == 0) return 37;
		if (cpu >= 6 && replay.shaders + replay.pipelines + replay.compute >= cpu) return 38;
	}
	if (const int failure = TestReplaySchedule(); failure != 0) return failure;
	std::puts("Pipeline compiler: replay schedule, parallelism, bounded admission, urgent work, drain, shutdown, error publication and "
	          "ordering passed");
	return 0;
}
