<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { Modal, Select, Input, Button, iconClass } from 'svelte-multistyle-ui';
  import { api, type Job } from '$lib/api';
  import { session } from '$lib/session.svelte';
  import { toast } from '$lib/toast.svelte';
  import { t } from '$lib/i18n.svelte';

  let jobs = $state<Job[]>([]);
  let types = $state<string[]>(['process_item', 'echo']);
  /** '' = all jobs, 'dead' = dead-letter queue. */
  let view = $state<'' | 'dead'>('');
  let loading = $state(false);
  let submitting = $state(false);
  let enqueueOpen = $state(false);

  let jobType = $state('process_item');
  let failUntilAttempt = $state('0');
  let waitSecs = $state('0');
  let maxAttempts = $state('5');

  const typeOptions = $derived(types.map((ty) => ({ value: ty, label: ty })));

  let pollTimer: ReturnType<typeof setInterval> | null = null;

  async function loadJobs() {
    loading = true;
    try {
      const res = await api.listJobs(view || undefined);
      jobs = res.data;
    } catch (e: any) {
      toast.error(e.message || 'Failed to load jobs');
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    loadJobs();
    api.jobTypes().then((r) => (types = r.data)).catch(() => {});
    pollTimer = setInterval(() => {
      if (jobs.some((j) => j.status === 'pending' || j.status === 'processing' || j.status === 'waiting')) {
        loadJobs();
      }
    }, 2500);
  });

  onDestroy(() => {
    if (pollTimer) clearInterval(pollTimer);
  });

  async function handleEnqueue(e: Event) {
    e.preventDefault();

    submitting = true;
    try {
      const payload: Record<string, any> = {};
      if (Number(failUntilAttempt) > 0) {
        payload.fail_until_attempt = Number(failUntilAttempt);
      }
      if (Number(waitSecs) > 0) {
        payload.wait_secs = Number(waitSecs);
      }

      await api.enqueueJob({
        job_type: jobType,
        payload,
        max_attempts: Number(maxAttempts) || 5,
      });
      toast.success(`Enqueued "${jobType}" job`);
      enqueueOpen = false;
      await loadJobs();
    } catch (err: any) {
      toast.error(err.message || 'Failed to enqueue job');
    } finally {
      submitting = false;
    }
  }

  async function handleRetry(id: number) {
    try {
      await api.retryJob(id);
      toast.info(`Job #${id} re-queued for retry`);
      await loadJobs();
    } catch (err: any) {
      toast.error(err.message || 'Retry failed');
    }
  }

  async function handleCancel(id: number) {
    try {
      await api.cancelJob(id);
      toast.info(`Job #${id} cancelled`);
      await loadJobs();
    } catch (err: any) {
      toast.error(err.message || 'Cancel failed');
    }
  }

  async function handleResume(id: number) {
    try {
      await api.resumeJob(id);
      toast.info(`Job #${id} woken from waiting state`);
      await loadJobs();
    } catch (err: any) {
      toast.error(err.message || 'Resume failed');
    }
  }
</script>

<section class="page-header">
  <div>
    <h1>Async Jobs Queue</h1>
    <p class="subtitle">
      Durable background jobs with step checkpointing, automatic retries, and waiting/deferral states.
    </p>
  </div>
  <div class="header-actions">
    <Button variant="outlined" onclick={loadJobs} disabled={loading}>
      <i class={iconClass} aria-hidden="true">refresh</i>
      <span>{loading ? 'Refreshing...' : 'Refresh'}</span>
    </Button>
    <Button variant="contained" onclick={() => (enqueueOpen = true)}>
      <span>Enqueue</span>
      <i class={iconClass} aria-hidden="true">add</i>
    </Button>
  </div>
</section>

<Modal bind:open={enqueueOpen} title="Enqueue Job" size="small">
  <form class="enqueue-modal-form" onsubmit={handleEnqueue}>
    <Select label="Job Type" options={typeOptions} searchable={false} bind:value={jobType} />
    <Input type="number" label="Simulate Failures (attempts)" bind:value={failUntilAttempt} />
    <Input type="number" label="Simulate Wait (secs)" bind:value={waitSecs} />
    <Input type="number" label="Max Attempts" bind:value={maxAttempts} />
    <div class="modal-actions">
      <Button variant="outlined" onclick={() => (enqueueOpen = false)}>Cancel</Button>
      <Button type="submit" variant="contained" disabled={submitting}>
        {submitting ? 'Enqueueing...' : 'Enqueue Job'}
      </Button>
    </div>
  </form>
</Modal>

<div class="card">
  <div class="tabs">
    <button type="button" class:active={view === ''} onclick={() => { view = ''; loadJobs(); }}>{t('jobs.all')}</button>
    <button type="button" class:active={view === 'dead'} onclick={() => { view = 'dead'; loadJobs(); }}>{t('jobs.deadLetter')}</button>
  </div>
  {#if jobs.length === 0}
    <p class="empty">{t('jobs.empty')}</p>
  {:else}
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th>Type</th>
            <th>Status</th>
            <th>Attempts</th>
            <th>Step State</th>
            <th>Last Error / Reason</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each jobs as job (job.job_id)}
            <tr>
              <td><code>{job.job_type}</code></td>
              <td><span class="status-pill status-{job.status}">{job.status}</span></td>
              <td>{job.attempts} / {job.max_attempts}</td>
              <td><code class="small-json">{job.step_state}</code></td>
              <td class="err-cell">{job.last_error || '—'}</td>
              <td class="actions-cell">
                {#if job.status === 'waiting'}
                  <button type="button" class="btn-small" onclick={() => handleResume(job.job_id)}>
                    Resume Now
                  </button>
                {/if}
                {#if job.status === 'dead' || job.status === 'cancelled'}
                  <button type="button" class="btn-small" onclick={() => handleRetry(job.job_id)}>{t('common.retry')}</button>
                {/if}
                {#if job.status === 'pending' || job.status === 'waiting' || job.status === 'dead'}
                  <button type="button" class="btn-small" onclick={() => handleCancel(job.job_id)}>{t('jobs.cancel')}</button>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .tabs { display: flex; gap: 0.5rem; margin-bottom: 0.75rem; }
  .tabs button {
    padding: 0.35rem 0.8rem;
    border: 1px solid var(--t-border);
    border-radius: 6px;
    background: var(--t-surface);
    color: var(--t-text);
    cursor: pointer;
  }
  .tabs button.active { background: var(--t-primary); color: var(--t-card-bg); border-color: var(--t-primary); }
  .page-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    margin-bottom: 1.5rem;
    gap: 1rem;
  }

  .subtitle {
    color: var(--t-text-hint, #64748b);
    margin: 0.25rem 0 0;
  }

  .card {
    background: var(--t-surface, #ffffff);
    border: 1px solid var(--t-border, #e2e8f0);
    border-radius: var(--t-radius, 10px);
    padding: 1.25rem;
    margin-bottom: 1.25rem;
  }

  .header-actions {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }

  .enqueue-modal-form {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .btn-small {
    padding: 0.3rem 0.6rem;
    border-radius: var(--t-radius, 6px);
    cursor: pointer;
    font-weight: 600;
    font-size: 0.8rem;
    background: transparent;
    border: 1px solid var(--t-border);
    color: var(--t-text);
  }

  .table-wrap {
    overflow-x: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.85rem;
  }

  th,
  td {
    text-align: left;
    padding: 0.65rem 0.5rem;
    border-bottom: 1px solid var(--t-border, #e2e8f0);
  }

  .status-pill {
    display: inline-block;
    padding: 0.2rem 0.55rem;
    border-radius: 999px;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: uppercase;
  }

  .status-completed {
    background: rgba(22, 163, 74, 0.14);
    color: var(--t-success, #15803d);
  }

  .status-pending,
  .status-processing {
    background: rgba(37, 99, 235, 0.14);
    color: var(--t-primary, #1d4ed8);
  }

  .status-waiting {
    background: rgba(217, 119, 6, 0.15);
    color: var(--t-warning, #b45309);
  }

  .status-dead {
    background: rgba(220, 38, 38, 0.15);
    color: var(--t-error, #b91c1c);
  }

  .small-json {
    font-size: 0.75rem;
    word-break: break-all;
  }

  .err-cell {
    max-width: 240px;
    font-size: 0.8rem;
    color: var(--t-text-hint, #64748b);
  }

  .empty {
    color: var(--t-text-hint, #64748b);
  }
</style>
