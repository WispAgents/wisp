// init.js: your own setup of wisp. Change it, then run `wisp plugin init` (or "Reload init.js" in Search).
// It runs in the app while it's open, sandboxed: no files, no network. `wisp` is all it has.
// It may read your tasks. To let it do more, add a line of its own that begins with "// may:" and names what, for example
// "// may: runtime:create". `wisp_plugin_schema` tells an agent every name; ask one to write this file for you.

// A key, a line in Search and a command in the prompt box, all at once.
wisp.action({ id: 'copy-branch', title: 'Copy the branch name', slash: 'branch', task: true }, async ({ task }) => {
  if (!task || !task.branch) return wisp.say('This task has no branch.');
  await wisp.copy(task.branch);
  wisp.say(`${task.branch} is copied.`);
});

// Words typed after a command come with it, and `wisp.keep` remembers them.
wisp.action({ id: 'note', title: 'Keep a note', slash: 'note' }, async ({ text }) => {
  const notes = (await wisp.kept('notes')) || [];
  if (text) await wisp.keep('notes', [...notes, text].slice(-50));
  wisp.say(text ? 'Noted.' : notes.slice(-1)[0] || 'No notes yet: /note and a few words.');
});

// Told when a task starts, asks, finishes or fails.
// wisp.on('task.done', (task) => wisp.mark(task.id, { text: 'new', tone: 'accent' }));
