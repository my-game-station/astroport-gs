#ifndef KYTY_PIPELINE_REPLAY_SCHEDULE_H_
#define KYTY_PIPELINE_REPLAY_SCHEDULE_H_

#include <chrono>
#include <condition_variable>
#include <cstddef>
#include <cstdint>
#include <mutex>
#include <set>
#include <utility>

namespace Libs::Graphics {

// Hands the pipeline replay's records (0 .. count - 1, most useful first) to its workers one at a time.
// A record whose shader modules are not published yet is set aside; when the shader replay has
// published more (looked at once per period) every such record is offered again, in order.
class PipelineReplaySchedule {
public:
	using Clock = std::chrono::steady_clock;

	// How far the shader replay is.
	struct Progress {
		uint64_t published = 0;
		bool     finished  = false;
		bool     operator==(const Progress&) const = default;
	};

	explicit PipelineReplaySchedule(Clock::duration period = std::chrono::milliseconds(250)): m_period(period) {}

	// Once, before the first Run.
	void Fill(uint32_t count) {
		std::scoped_lock lock(m_mutex);
		for (uint32_t record = 0; record < count; record++) m_ready.insert(m_ready.end(), record);
	}

	// A worker: returns after Stop, or once no record is left and none in progress can come back.
	// read_progress() runs under the schedule's lock and must not call back into it.
	// try_build(record, can_defer) runs without it and returns false when can_defer is set and the
	// record's modules are not published.
	template <typename ReadProgress, typename TryBuild>
	void Run(const ReadProgress& read_progress, const TryBuild& try_build) {
		std::unique_lock lock(m_mutex);
		while (!m_stop) {
			if (const auto now = Clock::now(); now >= m_next_look) {
				m_next_look = now + m_period;
				if (const Progress progress = read_progress(); progress != m_progress) {
					m_progress = progress;
					m_round++;
					m_ready.merge(m_deferred);
				}
			}
			if (m_ready.empty()) {
				if (m_deferred.empty() && m_deferrable == 0) return;
				// Only Stop signals: everything else that ends this wait is seen at the next look.
				m_wake.wait_until(lock, m_next_look, [this] { return m_stop; });
				continue;
			}
			auto       record    = m_ready.extract(m_ready.begin());
			const auto round     = m_round;
			const bool can_defer = !m_progress.finished;
			m_deferrable += can_defer ? 1 : 0;
			lock.unlock();
			const bool built = try_build(record.value(), can_defer);
			lock.lock();
			if (!can_defer) continue;
			m_deferrable--;
			// More was published during the attempt: its modules may be among it, so it stays ready.
			if (!built) (round == m_round ? m_deferred : m_ready).insert(std::move(record));
		}
	}

	// Ends every wait at once; records in progress finish.
	void Stop() {
		{
			std::scoped_lock lock(m_mutex);
			m_stop = true;
		}
		m_wake.notify_all();
	}

	// Records no worker has built or is trying.
	[[nodiscard]] size_t Waiting() const {
		std::scoped_lock lock(m_mutex);
		return m_ready.size() + m_deferred.size();
	}

private:
	const Clock::duration   m_period;
	mutable std::mutex      m_mutex; // guards everything below
	std::condition_variable m_wake;
	std::set<uint32_t>      m_ready;    // to try in this round
	std::set<uint32_t>      m_deferred; // tried in this round, modules not published
	uint32_t                m_deferrable = 0; // in progress and may still be set aside
	uint64_t                m_round      = 0; // grows when m_progress changes
	Progress                m_progress;
	Clock::time_point       m_next_look {};
	bool                    m_stop = false;
};

} // namespace Libs::Graphics

#endif // KYTY_PIPELINE_REPLAY_SCHEDULE_H_
