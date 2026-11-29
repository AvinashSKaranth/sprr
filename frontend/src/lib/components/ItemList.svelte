<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Item } from '../api';
  import { session } from '../session.svelte';
  import { Card, Button, Input, Alert, Chip, Modal } from 'svelte-multistyle-ui';

  let items = $state<Item[]>([]);
  let count = $state(0);
  let search = $state('');
  let statusFilter = $state('all');
  let isLoading = $state(false);
  let feedback = $state<{ type: 'success' | 'danger' | 'info'; message: string } | null>(null);

  // New item form
  let showCreateModal = $state(false);
  let newTitle = $state('');
  let newDesc = $state('');
  let newStatus = $state('todo');

  // Edit item form
  let editingItem = $state<Item | null>(null);
  let editTitle = $state('');
  let editDesc = $state('');
  let editStatus = $state('todo');

  async function loadItems() {
    if (!session.token) return;
    isLoading = true;
    try {
      const res = await api.listItems(session.token, search, statusFilter);
      items = res.data;
      count = res.count;
    } catch (err: any) {
      feedback = { type: 'danger', message: err.message };
    } finally {
      isLoading = false;
    }
  }

  onMount(() => {
    loadItems();
  });

  async function handleCreate(e: Event) {
    e.preventDefault();
    if (!session.token || !newTitle.trim()) return;

    try {
      await api.createItem(session.token, {
        title: newTitle,
        description: newDesc || undefined,
        status: newStatus,
      });
      feedback = { type: 'success', message: 'Item created successfully!' };
      newTitle = '';
      newDesc = '';
      showCreateModal = false;
      await loadItems();
    } catch (err: any) {
      feedback = { type: 'danger', message: err.message };
    }
  }

  function startEdit(item: Item) {
    editingItem = { ...item };
    editTitle = item.title;
    editDesc = item.description || '';
    editStatus = item.status;
  }

  async function handleUpdate(e: Event) {
    e.preventDefault();
    if (!session.token || !editingItem) return;

    try {
      await api.updateItem(
        session.token,
        editingItem.item_id,
        {
          title: editTitle,
          description: editDesc || undefined,
          status: editStatus,
        },
        editingItem._etag || String(editingItem.version)
      );
      feedback = { type: 'success', message: `Item #${editingItem.item_id} updated! (Optimistic lock validated)` };
      editingItem = null;
      await loadItems();
    } catch (err: any) {
      if (err.status === 409) {
        feedback = {
          type: 'danger',
          message: '409 Conflict: Record was modified by another concurrent request! Please refresh.',
        };
      } else {
        feedback = { type: 'danger', message: err.message };
      }
    }
  }

  async function handleDelete(id: number) {
    if (!session.token) return;
    if (!confirm('Are you sure you want to delete this item? (dbmr will soft-delete it)')) return;

    try {
      await api.deleteItem(session.token, id);
      feedback = { type: 'info', message: `Item #${id} soft-deleted.` };
      await loadItems();
    } catch (err: any) {
      feedback = { type: 'danger', message: err.message };
    }
  }
</script>

<div class="items-view">
  {#if feedback}
    <div style="margin-bottom: 1rem;">
      <Alert variant={feedback.type} dismissible ondismiss={() => (feedback = null)}>
        {feedback.message}
      </Alert>
    </div>
  {/if}

  <div class="toolbar">
    <div class="search-box">
      <input
        type="text"
        placeholder="Search items by title or description..."
        class="search-input"
        bind:value={search}
        oninput={() => loadItems()}
      />
    </div>

    <div class="filter-box">
      <select class="filter-select" bind:value={statusFilter} onchange={() => loadItems()}>
        <option value="all">All Statuses</option>
        <option value="todo">To Do</option>
        <option value="in_progress">In Progress</option>
        <option value="done">Completed</option>
      </select>

      <button type="button" class="btn-primary" onclick={() => (showCreateModal = true)}>
        + New Item
      </button>
    </div>
  </div>

  <div class="info-bar">
    <span>Scoped Workspace: <strong>{session.user?.tenant_id}</strong></span>
    <span>Total Items: <strong>{count}</strong></span>
  </div>

  {#if isLoading}
    <div class="loading-state">Loading items from dbmr...</div>
  {:else if items.length === 0}
    <Card>
      <div class="empty-state">
        <p>No items found in workspace "{session.user?.tenant_id}".</p>
        <button type="button" class="btn-secondary" onclick={() => (showCreateModal = true)}>
          Create your first item
        </button>
      </div>
    </Card>
  {:else}
    <div class="items-grid">
      {#each items as item (item.item_id)}
        <Card>
          <div class="item-card">
            <div class="item-header">
              <span class="item-id">#{item.item_id}</span>
              <div class="item-badges">
                <span class="version-badge">v{item.version}</span>
                <span class="status-badge status-{item.status}">{item.status}</span>
              </div>
            </div>

            <h3 class="item-title">{item.title}</h3>
            {#if item.description}
              <p class="item-desc">{item.description}</p>
            {/if}

            <div class="item-meta">
              {#if item.created_at}
                <small>Created: {new Date(item.created_at).toLocaleString()}</small>
              {/if}
            </div>

            <div class="item-actions">
              <button type="button" class="action-btn edit-btn" onclick={() => startEdit(item)}>
                Edit (Lock Check)
              </button>
              <button type="button" class="action-btn delete-btn" onclick={() => handleDelete(item.item_id)}>
                Delete (Soft)
              </button>
            </div>
          </div>
        </Card>
      {/each}
    </div>
  {/if}

  <!-- Create Modal -->
  {#if showCreateModal}
    <div
      class="modal-overlay"
      role="presentation"
      onclick={() => (showCreateModal = false)}
      onkeydown={(e) => e.key === 'Escape' && (showCreateModal = false)}
    >
      <div
        class="modal-content"
        role="dialog"
        tabindex="-1"
        onclick={(e) => e.stopPropagation()}
        onkeydown={(e) => e.stopPropagation()}
      >
        <Card>
          <div class="modal-body">
            <h2>Create New Scoped Item</h2>
            <form onsubmit={handleCreate}>
              <div class="form-group">
                <label for="create-title">Title *</label>
                <input id="create-title" type="text" required class="modal-input" bind:value={newTitle} />
              </div>
              <div class="form-group">
                <label for="create-desc">Description</label>
                <textarea id="create-desc" rows="3" class="modal-input" bind:value={newDesc}></textarea>
              </div>
              <div class="form-group">
                <label for="create-status">Status</label>
                <select id="create-status" class="modal-input" bind:value={newStatus}>
                  <option value="todo">To Do</option>
                  <option value="in_progress">In Progress</option>
                  <option value="done">Completed</option>
                </select>
              </div>
              <div class="modal-buttons">
                <button type="button" class="btn-secondary" onclick={() => (showCreateModal = false)}>Cancel</button>
                <button type="submit" class="btn-primary">Create Item</button>
              </div>
            </form>
          </div>
        </Card>
      </div>
    </div>
  {/if}

  <!-- Edit Modal -->
  {#if editingItem}
    <div
      class="modal-overlay"
      role="presentation"
      onclick={() => (editingItem = null)}
      onkeydown={(e) => e.key === 'Escape' && (editingItem = null)}
    >
      <div
        class="modal-content"
        role="dialog"
        tabindex="-1"
        onclick={(e) => e.stopPropagation()}
        onkeydown={(e) => e.stopPropagation()}
      >
        <Card>
          <div class="modal-body">
            <h2>Edit Item #{editingItem.item_id} (Optimistic Locking)</h2>
            <p class="lock-notice">Current Version: <strong>v{editingItem.version}</strong> (ETag: <code>{editingItem._etag || editingItem.version}</code>)</p>
            <form onsubmit={handleUpdate}>
              <div class="form-group">
                <label for="edit-title">Title *</label>
                <input id="edit-title" type="text" required class="modal-input" bind:value={editTitle} />
              </div>
              <div class="form-group">
                <label for="edit-desc">Description</label>
                <textarea id="edit-desc" rows="3" class="modal-input" bind:value={editDesc}></textarea>
              </div>
              <div class="form-group">
                <label for="edit-status">Status</label>
                <select id="edit-status" class="modal-input" bind:value={editStatus}>
                  <option value="todo">To Do</option>
                  <option value="in_progress">In Progress</option>
                  <option value="done">Completed</option>
                </select>
              </div>
              <div class="modal-buttons">
                <button type="button" class="btn-secondary" onclick={() => (editingItem = null)}>Cancel</button>
                <button type="submit" class="btn-primary">Save (With ETag If-Match)</button>
              </div>
            </form>
          </div>
        </Card>
      </div>
    </div>
  {/if}
</div>

<style>
  .items-view {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }
  .toolbar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }
  .search-box {
    flex: 1;
    min-width: 260px;
  }
  .search-input {
    width: 100%;
    padding: 0.6rem 0.85rem;
    border-radius: var(--t-btn-radius, 6px);
    border: 1px solid var(--t-border, #ccc);
    background: var(--t-surface, #fff);
    color: var(--t-text, #333);
    font-size: 0.95rem;
  }
  .filter-box {
    display: flex;
    gap: 0.75rem;
  }
  .filter-select {
    padding: 0.5rem 0.85rem;
    border-radius: var(--t-btn-radius, 6px);
    border: 1px solid var(--t-border, #ccc);
    background: var(--t-surface, #fff);
    color: var(--t-text, #333);
    font-size: 0.9rem;
    cursor: pointer;
  }
  .btn-primary {
    padding: 0.55rem 1.1rem;
    background: var(--t-primary, #0066cc);
    color: #fff;
    border: none;
    border-radius: var(--t-btn-radius, 6px);
    font-size: 0.9rem;
    font-weight: 600;
    cursor: pointer;
  }
  .btn-secondary {
    padding: 0.55rem 1.1rem;
    background: transparent;
    color: var(--t-text, #333);
    border: 1px solid var(--t-border, #ccc);
    border-radius: var(--t-btn-radius, 6px);
    font-size: 0.9rem;
    cursor: pointer;
  }
  .info-bar {
    display: flex;
    justify-content: space-between;
    font-size: 0.875rem;
    color: var(--t-text, #666);
    padding: 0 0.25rem;
  }
  .items-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 1rem;
  }
  .item-card {
    padding: 1rem;
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .item-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 0.5rem;
  }
  .item-id {
    font-weight: 700;
    font-size: 0.85rem;
    color: var(--t-text, #888);
  }
  .item-badges {
    display: flex;
    gap: 0.4rem;
  }
  .version-badge {
    padding: 0.15rem 0.45rem;
    background: rgba(0, 0, 0, 0.08);
    border-radius: 4px;
    font-size: 0.75rem;
    font-weight: 600;
  }
  .status-badge {
    padding: 0.15rem 0.5rem;
    border-radius: 4px;
    font-size: 0.75rem;
    font-weight: 600;
    text-transform: capitalize;
  }
  .status-todo { background: #e2e8f0; color: #334155; }
  .status-in_progress { background: #fed7aa; color: #9a3412; }
  .status-done { background: #bbf7d0; color: #166534; }
  .item-title {
    margin: 0.25rem 0 0.5rem 0;
    font-size: 1.15rem;
    color: var(--t-text, #222);
  }
  .item-desc {
    font-size: 0.9rem;
    color: var(--t-text, #555);
    flex: 1;
    margin-bottom: 0.75rem;
  }
  .item-meta {
    font-size: 0.75rem;
    color: #888;
    margin-bottom: 1rem;
  }
  .item-actions {
    display: flex;
    gap: 0.5rem;
    margin-top: auto;
  }
  .action-btn {
    flex: 1;
    padding: 0.45rem 0.5rem;
    font-size: 0.8rem;
    border-radius: var(--t-btn-radius, 4px);
    cursor: pointer;
    font-weight: 500;
  }
  .edit-btn {
    background: transparent;
    border: 1px solid var(--t-primary, #0066cc);
    color: var(--t-primary, #0066cc);
  }
  .delete-btn {
    background: transparent;
    border: 1px solid #ef4444;
    color: #ef4444;
  }
  .empty-state {
    padding: 2.5rem;
    text-align: center;
    color: var(--t-text, #666);
  }
  .loading-state {
    padding: 2rem;
    text-align: center;
    color: var(--t-text, #888);
  }
  .modal-overlay {
    position: fixed;
    top: 0; left: 0; right: 0; bottom: 0;
    background: rgba(0, 0, 0, 0.45);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
  }
  .modal-content {
    width: 100%;
    max-width: 480px;
    margin: 1rem;
  }
  .modal-body {
    padding: 1.5rem;
  }
  .lock-notice {
    font-size: 0.85rem;
    background: #f1f5f9;
    padding: 0.5rem 0.75rem;
    border-radius: 4px;
    margin-bottom: 1rem;
    color: #475569;
  }
  .form-group {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    margin-bottom: 1rem;
  }
  .form-group label {
    font-size: 0.875rem;
    font-weight: 500;
    color: var(--t-text, #333);
  }
  .modal-input {
    padding: 0.6rem 0.75rem;
    border-radius: var(--t-btn-radius, 6px);
    border: 1px solid var(--t-border, #ccc);
    background: var(--t-surface, #fff);
    color: var(--t-text, #333);
    font-size: 0.95rem;
  }
  .modal-buttons {
    display: flex;
    justify-content: flex-end;
    gap: 0.75rem;
    margin-top: 1.25rem;
  }
</style>
