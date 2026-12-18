<script lang="ts">
  // In-app guide to everything the app can do. Keep it in step with the features
  // (and with README.md when it describes the same thing).
  import Icon from '../lib/components/Icon.svelte'
  import { ui } from '../lib/ui.svelte'

  const sections = [
    ['start', 'Getting started'],
    ['keys', 'Search and keyboard shortcuts'],
    ['week', 'The week'],
    ['today', 'The Today view'],
    ['planning', 'Planning your day'],
    ['blocks', 'Time blocks, overlaps and suggested times'],
    ['dnd', 'Drag and drop'],
    ['routines', 'Routines and repeating tasks'],
    ['chores', 'Chores'],
    ['steps', 'Prerequisites and multi-step chores'],
    ['views', 'List, board and matrix'],
    ['focus', 'Focus timer'],
    ['tasks', 'Tasks and their details'],
    ['dayend', 'What happens at the end of the day'],
    ['projects', 'Projects and the inbox'],
    ['devices', 'Phones, tablets and sync'],
    ['install', 'Install on your phone, notifications'],
    ['desktop', 'Desktop app (Linux)'],
    ['android', 'Android app'],
    ['groups', 'Sharing with your household'],
    ['places', 'Places'],
    ['calendar', 'Your calendar and the agenda'],
    ['forges', 'Tasks from GitHub, GitLab and others'],
    ['servers', 'Sharing with other Streamline servers'],
    ['occasions', 'Namedays and birthdays'],
    ['tracking', 'Summary, journal and tracking'],
    ['goals', 'Long-term goals'],
    ['account', 'Account, users and API tokens'],
    ['soon', 'Coming later'],
  ]
</script>

<article>
  <h1>Help</h1>
  <p class="lead muted">How Streamline works and what you can do with it.</p>
  <button class="btn primary tour-btn" onclick={() => (ui.tour = 0)}><Icon name="target" size={16} /> Take the tour</button>

  <nav class="toc card" aria-label="Contents">
    {#each sections as [id, title] (id)}
      <a href="#{id}" onclick={(e) => { e.preventDefault(); document.getElementById(id)?.scrollIntoView({ behavior: 'smooth' }) }}>{title}</a>
    {/each}
  </nav>

  <section id="start">
    <h2>Getting started</h2>
    <ol>
      <li>Capture everything on your mind in the <a href="/inbox">Inbox</a>. Type and press Enter; don't worry about sorting yet.</li>
      <li>While typing a task you can also add its <em>Steps</em> (one per line; they become its checklist), or add it right away <em>as done</em> (to log something you did), <em>as waiting</em> for results from somewhere, or <em>as ongoing</em>.</li>
      <li>Create a few <a href="/projects">projects</a> (e.g. “House”, “Work”, “Garden”) and drag inbox tasks onto them.</li>
      <li>Each day, open <a href="/">Today</a>, pull in what you want to do, put fixed things on the timeline, and tick tasks off.</li>
    </ol>
    <p>New here? <strong>Take the tour</strong> (the button above, or in Settings) for a two-minute walk through where everything is. It's offered once when you first sign in.</p>
    <p>Tasks live in projects. Planning a day doesn't move them: the day plan is a separate layer on top, so your projects stay tidy.</p>
  </section>

  <section id="keys">
    <h2><Icon name="search" size={18} /> Search and keyboard shortcuts</h2>
    <p>
      <strong>Search</strong> (in the sidebar, the tab bar on phones, or <kbd>Ctrl K</kbd>, <kbd>⌘K</kbd> on a Mac, or
      <kbd>/</kbd>) finds tasks by title, notes and checklist steps, projects, routines, journal days and pages, even
      with letters missing or without accents. <kbd>Enter</kbd> opens what's chosen; on a task, <kbd>Tab</kbd> (or
      <strong>⋯</strong>) shows what you can do: complete, plan for today or tomorrow, focus on it, go to its project. If
      nothing fits, it offers to add what you typed to the inbox.
    </p>
    <p>
      Single keys, when you're not typing in a field: <kbd>n</kbd> new task, <kbd>j</kbd>/<kbd>k</kbd> move through the
      tasks on the page, then <kbd>x</kbd> complete, <kbd>t</kbd> plan for today, <kbd>f</kbd> focus, <kbd>Enter</kbd>
      open. <kbd>g</kbd> then a letter goes to a page (<kbd>g t</kbd> Today, <kbd>g i</kbd> Inbox, <kbd>g p</kbd> plan
      the day…). <kbd>?</kbd> lists them all.
    </p>
  </section>

  <section id="week">
    <h2><Icon name="columns" size={18} /> The week</h2>
    <p>
      <a href="/week">Week</a> (or <kbd>g w</kbd>) shows seven days at once, in one of two ways (the switch at the top;
      it's remembered):
    </p>
    <ul>
      <li><strong>Planner</strong>: a column per day with every planned task and how full the day is (planned time against free time, red when overbooked). Drag tasks between days, or in from the <em>Unplanned</em> list on the left; add a task straight to a day at the bottom of its column. A task with a time keeps it when moved.</li>
      <li><strong>Calendar</strong>: the days on an hour grid with your calendar events, tasks with a time and time blocks. Drag a task to another day or time; click anything to open it. Tasks without a time are counted under each day.</li>
    </ul>
  </section>

  <section id="today">
    <h2><Icon name="sun" size={18} /> The Today view</h2>
    <p>This is the start page. It shows what to expect today:</p>
    <ul>
      <li><strong>Up next</strong>: the next scheduled task, or the first one in your plan.</li>
      <li><strong>Timeline</strong>: tasks with a time, with a red line for “now”.</li>
      <li><strong>Plan</strong>: tasks you've pulled into the day without a fixed time, in your order.</li>
      <li><strong>Due &amp; overdue</strong>: open tasks whose due date has come, which aren't planned yet. Tap the sun to add one.</li>
      <li><strong>Done &amp; closed</strong>: what you finished (or missed) today.</li>
    </ul>
    <p>
      <strong>Pull in tasks</strong> opens your ready stack: every open task, grouped by project, with a search box. Tap
      a task to add it to the day. Typing in “Add a task for today…” creates a new inbox task that is already planned
      for today.
    </p>
    <p>Use the arrows next to the date to look at, and plan, other days.</p>
    <p>
      <strong>Activity log</strong>: each day keeps an automatic log of what happened — tasks completed, started,
      added, skipped or missed, focus time and planning — in time order. It's on the day view and in the evening
      review, and <em>Copy as text</em> gives you a summary to reflect on or paste elsewhere.
    </p>
    <p>
      <strong>Print the day</strong> (the list button next to the day's arrows, or <em>Print today</em> in search) makes an A4 sheet:
      calendar entries, then each task with a box to tick, its steps and a short code, and room for notes. It carries a
      QR code: scan it with any phone afterwards, no sign-in needed, to tick off what you did on paper. The link only
      works for that sheet's tasks and for 48 hours; completions are noted as done on paper.
    </p>
  </section>

  <section id="planning">
    <h2><Icon name="calendar" size={18} /> Planning your day</h2>
    <p>
      A few minutes of planning makes a day calmer. Streamline guides you through it in five short steps, either in
      the evening for tomorrow or in the morning for today (choose in <a href="/settings">Settings</a>):
    </p>
    <ol>
      <li><strong>Review</strong>: what got done, what was missed and what's still open. Finish, move, unplan or drop the open ones.</li>
      <li><strong>Look ahead</strong>: what's already scheduled for the day and what's due.</li>
      <li><strong>Pick</strong>: add tasks from your projects. The bar compares planned time (from estimates) with your free time and warns when the day is overbooked.</li>
      <li><strong>Arrange</strong>: drag to set the order, and drop tasks on the timeline to give them a time.</li>
      <li><strong>Confirm</strong>: mark the day as planned.</li>
    </ol>
    <p>
      At your planning time you get one reminder, and Today shows a banner until the day is planned (you can dismiss
      it). If you stop halfway, the planner picks up where you left off, on any device. Planned days show
      <em>✓ Planned</em> next to the date; tap it to adjust. Skipping planning is fine: Today still shows everything
      that's scheduled, due or carried over.
    </p>
    <p class="muted">“Free time” is the part of the day you set in Settings (e.g. 08:00–22:00) minus scheduled tasks.</p>
  </section>

  <section id="dnd">
    <h2><Icon name="grip" size={18} /> Drag and drop</h2>
    <dl>
      <dt>With a mouse</dt>
      <dd>Press on a task and move it.</dd>
      <dt>On a phone or tablet</dt>
      <dd>Press and hold a task for a moment, then move it (a short buzz tells you it's picked up). Or drag the grip <Icon name="grip" size={14} /> on the left straight away. Swiping normally just scrolls.</dd>
      <dt>With a keyboard</dt>
      <dd>Tab to a task's grip and use <kbd>↑</kbd> / <kbd>↓</kbd> to move it in the list.</dd>
    </dl>
    <p>Where you can drop things:</p>
    <ul>
      <li><strong>Within a list</strong>: reorder tasks or projects.</li>
      <li><strong>On a project, Inbox or Today</strong> in the sidebar (on a phone: the Today and Inbox tabs, or the rows on the Projects page): moves the task to that project, or plans it for today.</li>
      <li><strong>On the timeline</strong>: gives the task a time (in 15-minute steps). Drag a block to move it, drag its bottom edge to make it longer or shorter, drag its top edge to start earlier or later (the end stays), or drag it back into the Plan list to remove the time. Time blocks work the same way: move them by their label, resize them by either edge.</li>
    </ul>
    <p>
      <strong>Add something at a time</strong>: on empty time in the timeline, press and drag down (on a tablet or phone:
      hold for a moment first, then drag). Name it and choose <strong>Add task</strong> (planned at exactly that time) or
      <strong>Time block</strong> (e.g. “Deep work”). On touch screens the edges of blocks show a grip you can drag
      with a finger.
    </p>
    <p class="muted">Everything you can drag can also be done from the task's details, for small screens and keyboards.</p>
  </section>

  <section id="routines">
    <h2><Icon name="repeat" size={18} /> Routines and repeating tasks</h2>
    <p>Create them on the <a href="/routines">Routines</a> page. There are three kinds:</p>
    <ul>
      <li><strong>On a schedule</strong>: due on certain days, e.g. bins out every Tuesday, clean the bathroom on Mondays and Thursdays. Tick the days it runs on (all of them is every day); <em>More options</em> has every N days, monthly (also “last day”, e.g. pay rent on the 1st), yearly, or any iCalendar rule.</li>
      <li><strong>At a fixed time</strong>: e.g. vitamins every morning at 8:00, or gym on Mondays and Wednesdays at 18:00 (the same day chips). It appears on the day's timeline by itself.</li>
      <li><strong>N times a week or month</strong>: e.g. laundry twice a week, any day you like. Today shows them under “This week / month” with your progress (1/2).</li>
    </ul>
    <p>
      Each occurrence is an ordinary task: plan it, focus on it, <strong>move it to another day</strong> when something
      clashes (it keeps its time), or <strong>Skip this time</strong> (routines only: a chore can't be skipped). The Routines page shows how this week is going,
      e.g. “3 of 4 this week” — skipped or deleted ones count as not done. Editing
      that task changes only that occurrence; <strong>Edit routine</strong> changes it from a date on, and earlier
      occurrences keep their history. Occurrences appear the day before (so you can plan them in the evening), but
      can only be ticked off from their day on (the tick shows “From Thursday”); move one to an earlier day to do it
      early, or skip it.
    </p>
    <p>
      What happens when one isn't done depends on its type (<em>If not done in time</em> in the routine):
      a <strong>routine</strong> is <em>missed if not done</em> (the default for fixed-time ones), a
      <strong>chore</strong> <em>carries on until done</em> (the default for scheduled ones), and “N times” routines
      are missed if the week or month ends first. A chore never piles up: when its next day comes while the last one
      is still open, the old one rolls on into the new one (it's skipped, and the new one takes over its place in your
      plan and how many days it has been carried), so there's only ever one to do. Doing it counts for its latest day,
      and the ones that rolled on don't break your streak.
    </p>
    <p>
      <strong>Streaks.</strong> A routine (not a chore) keeps a streak: how many times in a row it was done. It shows as
      🔥 on the routine's task once it's 2 or more, and on the Routines page. Open the routine to see the streak, your best
      one and the last four weeks as a chain of days (green: done, red: missed, outlined: still to do, faded: nothing due).
      Skipped ones don't break it, a missed one does. A <strong>chore</strong> has no streak, and can't be skipped or
      marked <em>won't do</em>: it stays until it's done. For things you <em>don't</em> do, like “No sweets today”, add a
      <a href="/goals">habit</a>: it has a streak too.
    </p>
    <p>
      <strong>Day streaks.</strong> Two more streaks are about whole days. <em>Planned the next day</em>: a day counts when
      you planned the next one before it began (planning in the morning is too late for this one).
      <em>Everything done</em>: a day counts when every task planned for it was done; a day with nothing planned doesn't
      count either way, and skipped tasks don't spoil it. Today shows <strong>🏆 All done today!</strong> once everything
      planned is done, and 🔥 badges once a run reaches 2 days. The <a href="/summary">Summary</a> page shows both streaks,
      your best ones and the last four weeks.
    </p>
  </section>

  <section id="chores">
    <h2><Icon name="home" size={18} /> Chores</h2>
    <p>
      The <a href="/chores">Chores</a> page keeps the things that need doing again and again. A chore is for a
      <strong>group</strong> (“Wash dishes” for the household) or <strong>personal</strong> (“Walk the dog”); switch
      between <em>Group</em>, <em>Personal</em> and <em>All</em> at the top. Add a new one at the bottom and pick who
      it's for.
    </p>
    <p>
      <strong>Add now</strong> puts it on today's plan; <strong>Schedule…</strong> adds it for a day you choose.
      <strong>Repeat…</strong> makes it a routine (filled in from the chore; pick the days), and from then on it shows
      how often it repeats. A household's chore becomes a shared task that anyone in the group can tick off. Like every
      chore, it can't be skipped: it stays until it's done.
    </p>
    <p>
      “Add a task…” suggests chores as you type, with a <em>chore</em> tag and who they're for. The pencil on a chore
      edits its steps, kinds and estimate; any default task can be made a chore in Settings → Default tasks.
    </p>
  </section>

  <section id="steps">
    <h2><Icon name="list" size={18} /> Prerequisites and multi-step chores</h2>
    <p>
      A task can <strong>wait for</strong> other tasks: open it and choose <em>Must be done after…</em>. Until those are
      done it shows <em>⏳ Waiting on …</em>, stays out of the ready stack and the planner, and isn't counted as missed.
      The moment the last one is done it becomes ready, on every device. Optionally it waits a bit longer first
      (<em>then wait 1h</em>, while a machine runs) and tells you when it's ready. If a prerequisite is skipped or
      deleted, the waiting task is freed.
    </p>
    <p>
      <strong>Waiting for results.</strong> Some work is done but you can't finish it yet: a model is training, a build
      runs, you've sent an e-mail and need the reply. Open the task and choose <em>Wait for results…</em> (or the same
      button in the focus view), say what you're waiting for and when to check back: in 30 minutes, 1, 2 or 4 hours,
      tomorrow morning, at a time you pick, or no time. While it waits it needs nothing from you: it leaves Up next and
      the ready stack, takes no time on the timeline (a dashed line marks the check-back time), isn't counted as
      missed and carries on to the next day. Today lists it under <em>Waiting for results</em>, and the board has a
      <em>Waiting</em> column. At the check-back time you get a reminder and the task comes back at the top of Up next
      with <em>Check back</em>: mark it done, wait more, or go back to work on it. Without a time it waits until you
      change it.
    </p>
    <p>
      <strong>Ongoing tasks.</strong> Some things aren't done in one go but kept at over a while: reading a book,
      practising the piano this month, a course. Add them <em>as ongoing</em>, or turn on <em>Ongoing</em> in a task.
      They show every day of their period under <em>Ongoing</em> on Today, and the round button means <em>worked on it
      today</em> rather than done; the task counts the days (in total, this week and in a row). Give it a start and an
      end date if you like; it's never carried over or missed. When you're through, press <em>Finish</em> in the task;
      once its end date has passed it asks you to finish it or give it more time.
    </p>
    <p>
      <strong>Multi-step chores</strong> (on the <a href="/routines">Routines</a> page) do this for you. Laundry is a
      chain: wash → dry → iron → fold, with variants that leave steps out (delicates skip the dryer, towels skip
      ironing). <em>Start</em> it, pick the loads, and each load gets its own chain; only the current step of each shows
      up in your lists. The dots on a step show how far along the chain is. A multi-step chore in a project shared
      with your household is the household's: everyone sees it under <em>Shared with …</em> on the Routines page and
      anyone can start it. With no project, or a project of your own, it's yours alone.
    </p>
  </section>

  <section id="views">
    <h2><Icon name="columns" size={18} /> List, board and matrix</h2>
    <p>
      <a href="/tasks">All tasks</a>, the Inbox and every project can be shown in three ways (switch at the top; each
      place remembers its choice, on all your devices):
    </p>
    <ul>
      <li><strong>List</strong>: the normal ordered list.</li>
      <li>
        <strong>Board</strong>: columns by <em>status</em> (To do, In progress, Waiting, Done), <em>project</em>
        (subprojects inside a project), <em>difficulty</em> or <em>task type</em>. Drag a card to another column to change
        that property, or within a column to reorder. Marked something done by mistake? Drag it from <em>Done</em>
        back to <em>To do</em>.
      </li>
      <li>
        <strong>Matrix</strong>: urgent/important quadrants (Do first, Schedule, Delegate, Later). Dragging a task to
        another quadrant sets its urgency and importance, keeping finer values (like “very important”) when only the
        other axis changes.
      </li>
    </ul>
    <p class="muted">These are just views: the tasks stay where they are, with the same order and details.</p>
  </section>

  <section id="focus">
    <h2><Icon name="target" size={18} /> Focus timer</h2>
    <p>
      Open a task and choose <strong>Focus on this</strong> (or <strong>Focus</strong> on “Up next”). The focus view
      shows just that task with a Pomodoro timer: 25 minutes of focus, then a 5-minute break, and a longer break after
      every 4 rounds (change the lengths in <a href="/settings">Settings</a>).
    </p>
    <ul>
      <li>Pause, resume, skip or stop at any time. A chime and a buzz tell you when an interval ends.</li>
      <li>The timer runs on the server: start it on your phone and the same countdown shows on your computer. Leave the focus view and a small timer stays in the corner.</li>
      <li>Focus time is added to the task's <em>time spent</em>, so you can compare it with your estimate. Starting focus also marks the task <em>in progress</em>.</li>
      <li>From the focus view: mark the task done (the next planned task starts), set it <em>waiting for results</em> and move on, snooze it to tomorrow, or jump to the next task.</li>
      <li><strong>Mute speakers while working</strong> and <strong>Timer on every screen</strong> (both under the timer, off until you turn them on; your choice is kept for next time). They need the <a href="#desktop">desktop app</a>, and every computer running it follows them, whichever device started the timer. Speakers are muted only while a focus interval runs and come back as they were for breaks and pauses. The timer can be small in a corner of each monitor (it ignores the mouse), full screen, or full screen only on breaks; it's blue while working and green on breaks. Full screen covers only a running interval: press <em>Esc</em> (or <em>Hide</em>) to put it away until the next one.</li>
      <li><strong>Better estimates</strong>: Streamline compares each finished task's estimate with the focus time you actually spent on it. Once it has a few, the task sheet says when tasks like this usually take longer (or shorter) and offers a realistic estimate, and <a href="/trends">Trends</a> shows how close your estimates are. Turn on <em>Plan with realistic times</em> in <a href="/settings">Settings → Daily planning</a> to count planned time that way, so days stop overflowing.</li>
    </ul>
  </section>

  <section id="tasks">
    <h2><Icon name="edit" size={18} /> Tasks and their details</h2>
    <p>Tap a task, or its pencil button, to open its page (each task has its own address, <code>/task/…</code>, so you can bookmark it or go back to where you were). Changes save immediately. With a mouse, rest the pointer on a task for a moment to see its main facts (when, due date, estimate, checklist, project, the start of its notes) without opening it. The arrows at the top of every page go back and forward through the pages you opened, like a browser's (also in the installed phone app, which has no browser buttons).</p>
    <ul>
      <li><strong>Day plan</strong>: plan it for today, tomorrow or any date, set a time and a duration, or unplan it.</li>
      <li><strong>Project</strong> and <strong>due date</strong>.</li>
      <li><strong>Estimate</strong>: how long you think it takes. Used for “time left” on the Today view and as the default block length on the timeline.</li>
      <li><strong>Difficulty</strong> (easy, medium, hard), <strong>importance</strong> and <strong>urgency</strong>. Important and urgent tasks get a label in lists. Later these will drive the planner and the priority matrix.</li>
      <li><strong>Checklist</strong>: the steps inside a task (Do laundry: sort, wash, hang, fold). Tick them as you go; lists, the timeline and the board show how far along it is (2/4). On the timeline, hover a task (or long-press it on a phone, or tap its 2/4) to tick steps without opening it; the <a href="/agenda">Agenda</a> lists the steps under each task. Steps can be done on different days: each day's log shows the steps done that day. Ticking the last step completes the task; unticking a step reopens it. A task carried to the next day keeps its ticks. Routines can have a checklist too: each occurrence starts unticked.</li>
      <li><strong>Notes</strong>: details and links.</li>
      <li><strong>Save as default task</strong> (at the bottom): keep a ready-made copy (title, checklist, estimate and the rest) of a task you add often. Click into any “Add a task…” field and your default tasks drop down; typing narrows them (<em>laun…</em>), and the arrow keys and Enter pick one. Enter without picking one adds what you typed. A default task can have <strong>kinds</strong> (laundry: linen, colours; garbage: bio, paper): picking it asks which kinds this time, and each becomes its own task (“Laundry: linen”) with the kind's own steps or the default task's. Typing a kind's name (<em>lin…</em>) finds it too. Its checklist starts unticked. Manage them in <a href="/settings#default-tasks">Settings → Default tasks</a>, where you can also share them with a group.</li>
      <li><strong>Won't do</strong> closes a task without completing it. <strong>Delete</strong> removes it.</li>
    </ul>
    <p>Completing a task shows an <em>Undo</em> button for a few seconds.</p>
    <p>
      <strong>Done on another day?</strong> A done task's details show <em>Done on</em> with a date and time you can
      change (not into the future); the day's log, summary and weekly review then count it on that day. On the
      <a href="/week">Week</a> planner you can also drag a done task to the day you did it, up to today. Ticking a task
      off on a past day's page dates it on that day.
    </p>
  </section>

  <section id="dayend">
    <h2><Icon name="repeat" size={18} /> What happens at the end of the day</h2>
    <p>Each task has a type that decides what happens if it's planned for a day but not done:</p>
    <ul>
      <li><strong>Carry on</strong> (default): it moves to the next day and shows how many days it has been carried over (e.g. <Icon name="repeat" size={12} /> 2d).</li>
      <li><strong>Expires</strong>: for things that only make sense that day (take vitamins, water the plants). It's marked <em>missed</em> and doesn't follow you around.</li>
    </ul>
    <p>
      Your day ends at <strong>04:00</strong> by default, so a late evening still counts as the same day. You can change
      this and your timezone in <a href="/settings">Settings</a>.
    </p>
    <p>To push a task to later yourself, open it and plan it for another day.</p>
  </section>

  <section id="projects">
    <h2><Icon name="folder" size={18} /> Projects and the inbox</h2>
    <p>
      The <strong>Inbox</strong> holds tasks that don't belong to a project yet. It's the place to capture things quickly
      and sort them later: drag them onto a project, plan them for a day, or delete them.
    </p>
    <p>
      <strong>Projects</strong> group related tasks. From a project's <Icon name="more" size={14} /> menu you can
      rename it, pick a colour, move it under another project, archive it (hides it but keeps everything) or delete it
      together with its tasks. The sun button on a task plans it for today.
    </p>
    <p>
      A task can be listed in <strong>several projects</strong>: open it and use <em>Also in → + Add project</em>
      (e.g. “buy a garden hose” for both <em>Cottage</em> and <em>Shopping</em>). Its main project is where it was
      created; deleting another project only removes the link.
    </p>
    <p>
      <strong>Subprojects</strong> break bigger things down, as deep as you like. For example, “Paper” can contain
      “Research”, “Analysis” and “Writing”, and “Writing” can contain “Draft 1”. Add one with “Add a subproject…” at
      the bottom of a project, or drag a project onto the middle of another project on the Projects page. Dragging near
      a project's top or bottom edge reorders instead.
    </p>
    <p>
      To turn a subproject into a full project of its own, choose <strong>Make top-level project</strong> in its
      <Icon name="more" size={14} /> menu, or drag it between the top-level projects on the Projects page. Its tasks
      and subprojects come with it.
    </p>
    <p>
      A project's page shows its own tasks and a section for each subproject; drag tasks between the sections. Counts
      on the Projects page include subprojects. Archiving or deleting a project also archives or deletes its
      subprojects.
    </p>
    <p>
      Every project gets its own <strong>colour and shape</strong> (a red circle, a blue square, a green triangle…) so
      you can spot it in lists; subprojects keep their parent's colour with a shape of their own. Change them in the
      project's <Icon name="more" size={14} /> menu.
    </p>
    <p>
      Every project has a <strong>description</strong> at the top of its page: what it's about, goals, notes and
      links (web addresses become clickable). Use <em>Add a description</em> or <em>Edit description</em>.
    </p>
    <p>
      Not everything is under way yet. Tick <strong>Just an idea for now</strong> when you add a project, or choose
      <em>Move to ideas</em> in its <Icon name="more" size={14} /> menu. An <span class="idea-tag">Idea</span> stays in
      the Projects list with a grey tag and an empty grey circle, and you can add a description, tasks and subprojects to it, but nothing in it
      asks for attention: its tasks stay out of Today, the planning wizard, All tasks and reminders, can't be planned,
      and are never missed or carried over. Its routines don't run. When you're ready, press
      <strong>Activate</strong> on its page and everything in it works normally. Moving a project to ideas takes its
      open tasks off your plan from today on. An idea can also sit inside an active project: tick
      <em>Just an idea for now</em> under “Add a subproject…”.
    </p>
    <p>
      <strong>Process the inbox</strong> (the button on the <a href="/inbox">Inbox</a>, when something needs a decision)
      goes through what's in the inbox one item at a time, oldest first, and you decide with one key: <kbd>x</kbd> done,
      <kbd>f</kbd> do it now (focus), <kbd>t</kbd> today, <kbd>m</kbd> tomorrow, <kbd>d</kbd> another day, <kbd>p</kbd> to a
      project (type a few letters, Enter), <kbd>a</kbd> waiting, <kbd>Del</kbd> won't do, <kbd>s</kbd> skip. <kbd>1</kbd>–<kbd>5</kbd>
      set an estimate on the way, and <kbd>u</kbd> undoes the last decision. Tasks that are planned, waiting or from a
      routine aren't asked about.
    </p>
  </section>

  <section id="devices">
    <h2>Phones, tablets and sync</h2>
    <p>
      Open the same address on any device on your network and sign in. Changes appear on your other devices
      instantly. The dot next to “Streamline” in the sidebar is green while live sync is connected.
    </p>
    <p>
      In the browser, a change you make while offline is rejected with a message and undone. The <strong>Linux desktop
      app</strong> works offline: it keeps a copy of your data, and changes you make offline wait on the computer (the
      banner says how many) and are sent when the server is back. If the same thing was changed elsewhere meanwhile, the
      newer change wins, field by field; a short note then says what was kept, and a change to something deleted
      elsewhere is dropped. Adding, editing and deleting tasks, planning, projects, routines, the journal, health and
      logged values work offline; a few other actions (starting a workflow, splitting a task, settings) need the server.
    </p>
  </section>

  <section id="groups">
    <h2><Icon name="users" size={18} /> Sharing with your household</h2>
    <p>
      Create a group in <a href="/settings">Settings</a> (e.g. “Family”) and add people. Then share a project with it
      (project <Icon name="more" size={14} /> menu → <em>Shared with</em>): its subprojects, tasks and routines are shared
      too. Tasks and routines without a project can be shared on their own.
    </p>
    <ul>
      <li>Everyone in the group sees shared things, and <strong>anyone can complete them</strong> — it shows who did (“✓ Anna”).</li>
      <li>Changes appear instantly for everyone: when someone takes out the garbage, it disappears from your list too.</li>
      <li>Repeating chores (bins out every Tuesday) have one shared occurrence, not one each.</li>
      <li>Routines and multi-step chores in a shared project are listed on the Routines page under <em>Shared with …</em>, apart from your own.</li>
      <li><strong>Who does it:</strong> a shared task can be given to one person (in the task, <em>Who does it</em>). Everyone still sees it with that person's name (“→ Ben”), and anyone can tick it off, but it only shows up in Ben's Today, planner and morning digest. <em>Anyone in …</em> leaves it up for grabs.</li>
      <li>Routines and multi-step chores can give everything they make to one person, or let people <strong>take turns</strong> (switch it on under <em>Who does it</em>; tap people in the order they go): one occurrence each for a routine, one run each for a multi-step chore. When you start a multi-step chore it shows whose turn it is; pick someone else for just this run, and the turns stay where they were. Every step of a run goes to the same person.</li>
      <li>Someone who leaves the group drops out of the turns, and what was theirs goes back to anyone.</li>
      <li>A shared routine with a fixed time (walk the dog at 7:30) lands on every member's timeline at that time. Whoever does it ticks it off, and it leaves everyone else's day at once.</li>
      <li>Each person plans their own day: you can put a shared chore on your plan without it landing on anyone else's.</li>
      <li>Your day plans, focus time, activity log and notes are never shared.</li>
    </ul>
  </section>

  <section id="places">
    <h2><Icon name="pin" size={18} /> Places</h2>
    <p>
      Give tasks a place where they have to be done (Home, Cottage, Town, Office…). Create places in
      <a href="/settings">Settings</a>; a project can give new tasks a default place, and routines a place for each
      occurrence. A task's place can differ from its project's: “buy a garden hose” for the cottage is done in town.
    </p>
    <p>
      Choose where you are in <a href="/settings">Settings</a> (<em>I'm currently at</em>). The ready stack, planner,
      All tasks, board and matrix then show only what can be done there, plus tasks without a place. Project pages and
      your day plan always show everything.
    </p>
    <p>
      Prefer it automatic? Save a location for your places and turn on <em>Detect my place by GPS</em> in Settings.
      Browsers only allow this over HTTPS; on a plain <code>http://</code> address you pick the place by hand.
    </p>
  </section>

  <section id="account">
    <h2><Icon name="settings" size={18} /> Account, users and API tokens</h2>
    <ul>
      <li><strong>Profile</strong>: your name, timezone, day end, the language used for dates, and which day your week starts on.</li>
      <li><strong>Password</strong>: changing it signs out your other devices.</li>
      <li><strong>Users</strong> (admins): add people from your household, reset passwords. There is no public sign-up.</li>
      <li><strong>API tokens</strong>: let scripts and other apps use Streamline (<code>Authorization: Bearer …</code> on <code>/api/v1</code>). The README lists the endpoints.</li>
    </ul>
  </section>

  <section id="blocks">
    <h2><Icon name="zap" size={18} /> Time blocks, overlaps and suggested times</h2>
    <p>
      Split your days into <strong>time blocks</strong> with a theme: “Deep work” in the morning for hard tasks, “Admin” after
      lunch for easy ones. Make <strong>day templates</strong> in <a href="/settings">Settings</a> and give each the weekdays
      it's for; the coming week's days get their blocks automatically. On the timeline, drag a block's label to move it,
      drag the little bar at its bottom right to resize it, or click the label to edit it. The <em>Blocks…</em> menu
      above the timeline switches a day to another template, adds a block, or removes them all. A day you've changed by
      hand keeps your changes.
    </p>
    <p>
      The <a href="/week-template">week editor</a> (<em>Templates</em> on the Week page) shows a whole week on an hour grid:
      choose a day template for each weekday, draw a block by dragging over empty time, drag a block to move it or its top
      or bottom edge to resize it (15-minute steps), and tap a block to edit its theme, times and kind of work. Every drag
      has a menu alternative in the block's sheet and the <em>Add block</em> buttons.
    </p>
    <ul>
      <li><strong>Routines and tasks in blocks:</strong> drag a routine, or a new task, from the list beside the grid into a block (or use <em>Add routine…</em> and <em>Add a task</em> in the block's sheet). On each day the template sets up, a routine due that day goes into the block (an N-per-week routine: one of the slots still open that week), and each task is made fresh for that day. They're laid one after another from the block's start, by their estimates (30 minutes if none), around what's already scheduled; what doesn't fit is planned for the day without a time. A routine you've already planned yourself stays where you put it, and a task you deleted or moved isn't made again. Fixed-time routines plan themselves at their own time.</li>
      <li><strong>Week templates:</strong> the <em>usual week</em> applies by default; one week template can alternate with it every other week (from the week you choose), and others can cover dates, like a holiday week with no blocks. Dates win over the alternating week, and that over the usual week. The weekdays in Settings are the usual week's.</li>
      <li><strong>Preview:</strong> days are set up 8 days ahead. Later days on the Week page show their template's blocks, routines and tasks faded and marked <em>Preview</em>; a “?” marks a routine that only comes if it has a slot left. Changing a template changes the days set up automatically too, except days you've changed by hand; what was already planned stays.</li>
      <li><strong>Overlaps:</strong> when a scheduled task overlaps a calendar event or another task, it's outlined in red and a banner offers <em>Move to free time</em>, <em>Shorten</em> or <em>Unschedule</em>. If a calendar change causes an overlap today or tomorrow, you get a notification.</li>
      <li><strong>Suggest times:</strong> in the planner's <em>Arrange</em> step, Streamline proposes times for the tasks you picked: overdue and due-soon first, then urgent and important; hard tasks in “hard” blocks, easy ones in “easy” blocks; always in free time. Each suggestion says why. Untick what you don't want and press <em>Use selected</em>.</li>
      <li>All-day events don't block time unless you tick <em>all-day = busy</em> for that calendar in Settings.</li>
    </ul>
  </section>

  <section id="calendar">
    <h2><Icon name="calendar" size={18} /> Your calendar and the agenda</h2>
    <p>
      Connect your calendar in <a href="/settings">Settings</a> → <em>Calendar</em> with its CalDAV address, username
      and password: the same details a calendar app like Evolution or Thunderbird asks for. It works with Nextcloud,
      Fastmail, iCloud (use an app-specific password), mailbox.org, Radicale and other CalDAV servers. Google Calendar
      needs a sign-in flow that isn't supported yet.
    </p>
    <ul>
      <li>Events show on the day's timeline in their calendar's colour, next to your scheduled tasks. All-day events appear above it.</li>
      <li>Busy events count against the day's free time in the planner; events marked “free” are striped and don't.</li>
      <li><a href="/agenda">Agenda</a> shows a week at a time: events and timed tasks, day by day, with each task's checklist under it to tick.</li>
      <li><strong>Tap an event</strong> to put it in a project (for a repeating event, every time it repeats) and to add todos for it, e.g. “Prepare the agenda” for a meeting. Todos are due on the event's day and go into its project; the event shows how many are done (✓ 1/2), the project page lists its upcoming events, and the todo links back to its event.</li>
      <li>Streamline only reads your calendar. It checks for changes every 15 minutes, or press <em>Sync now</em>.</li>
      <li>Untick a calendar to hide it, or pick another colour. If the server can't be reached, the last known events stay and Settings shows the error.</li>
      <li>Your password is stored encrypted on the server and never sent back to the browser. Other people never see your events: a todo for one of your events in a shared project is visible to the group, but not the event it's for.</li>
    </ul>
    <p>
      <strong>Your tasks in your calendar</strong>: in <a href="/settings#calendar">Settings → Calendar</a>, choose a calendar to show
      your tasks with a time in, as busy time, so others looking at your calendar see you're taken. They follow your
      plan within a minute (moved, rescheduled or removed), from yesterday to two weeks ahead; titles can be hidden
      (“Busy”). A separate calendar, say “Streamline”, keeps them apart; turning it off removes them again.
    </p>
  </section>

  <section id="forges">
    <h2><Icon name="inbox" size={18} /> Tasks from GitHub, GitLab and others</h2>
    <p>
      In <a href="/settings#forges">Settings → GitHub, GitLab and others</a>, connect an account on GitHub, GitLab
      (gitlab.com or your own) or Gitea/Forgejo (Codeberg too) with an access token made there; the settings say which
      kind. Several accounts can be connected at once.
    </p>
    <ul>
      <li>What's yours arrives as tasks: issues and pull/merge requests assigned to you, reviews requested from you, and where you're mentioned. Each can be switched off per account (mentions can be a lot).</li>
      <li>Each issue or pull request becomes one task, with a link to open it there. Delete a task you don't want and it isn't brought back.</li>
      <li><strong>Projects</strong>: rules like <code>acme/*</code> → <em>Work</em> put a repository's tasks into a project; the first matching rule decides, anything else goes to the inbox.</li>
      <li>Streamline checks every 10 minutes (or press <em>Check now</em>). Once an issue is closed or merged, or is no longer assigned to you, its task is completed by itself.</li>
      <li>Read-only: completing the task doesn't close anything there. The token is stored encrypted and never sent back to the browser; if it stops working, Settings shows the error and the tasks stay as they were.</li>
      <li>Removing an account removes its open tasks too; finished ones stay in your history.</li>
    </ul>
  </section>

  <section id="servers">
    <h2><Icon name="users" size={18} /> Sharing with other Streamline servers</h2>
    <p>
      Someone who runs their own Streamline can work on one of your projects without an account here, and you can join
      theirs the same way.
    </p>
    <ul>
      <li><strong>Sharing yours:</strong> share a top-level project with a group you own, then in the project's menu choose <em>People on other servers</em> → <em>Make an invite link</em>. Send the link to one person; it works once, for 7 days. They join that group for this project only.</li>
      <li><strong>Joining theirs:</strong> paste the link you were sent in <a href="/settings#remote-projects">Settings → Projects from other servers</a>. The project appears with your own, marked <em>From</em> their server. Work on it as usual: plan its tasks on your days, tick them off, add tasks, steps and subprojects.</li>
      <li>Changes go through the project's own server, and arrive on the other side within moments. If that server can't be reached, the project is read-only until it's back, and says so.</li>
      <li>Your day plans, journal, tracking, calendar and focus time stay on your server. Places, workflows and custom task types aren't shared.</li>
      <li>The project's owner can remove someone (same menu), and you can leave in Settings; either way their copy disappears.</li>
    </ul>
  </section>

  <section id="tracking">
    <h2><Icon name="book" size={18} /> Summary, journal and tracking</h2>
    <p>
      The <a href="/tracking">Tracking</a> page (in the menu under <em>Reflect</em>, and <em>Track</em> in the phone's tab bar) and the <em>Track</em> card on the Today view log your mood (tap a face whenever you think of it: each tap is a new entry with its time, and the day shows the average and how it went through the day), weight, water, and anything you add yourself in
      <a href="/settings#tracking">Settings → Tracking</a> (sleep, steps, coffee, “took vitamins”…). Log as often as you like; each metric
      decides how a day's values combine (latest, average, sum or highest).
    </p>
    <ul>
      <li><strong>The Tracking page</strong> shows one day at a time (the arrows go back through past days): each metric with its value, everything logged that day (tap × to remove an entry) and a bar for each of the last 7 days (tap one to go to that day). Health and habits are there too.</li>
      <li><strong>Water</strong> is built in, like mood and weight: tap <em>+100 ml</em>, <em>+200 ml</em> or <em>+1 l</em> for each glass or bottle and the day adds up (“1.3 l today”), or type another amount. Each tap can be undone from the message that appears. Water stays in ml with imperial units too.</li>
      <li><strong>Quick amounts</strong>: any number metric can have up to 6 buttons that each log that much (coffee: +1). Set them in Settings → Tracking as numbers separated by commas; a metric whose amounts add up should combine its day as <em>sum</em>.</li>
      <li><strong>Choose what to track</strong> in Settings → Tracking: give each metric an emoji, change the order with the arrows, and hide what you don't use (built-ins can be hidden, not deleted; your own can be deleted). The suggestions (sleep, steps, coffee, energy…) add a ready-made metric with one tap.</li>
      <li><strong>Health</strong>: once a day, tap how you are: feeling great, OK, not feeling well, sick or injured. Sick asks what it is (cold, flu, fever, stomach, headache, other) and injured asks where (back, neck, hand, arm, knee, foot, other); add a note if you like. It's on the Today view's <em>Track</em> card, in the planner's reflection step and on the summary (where you can fill in past days). Sick and injured days are marked on the month calendar, and <a href="/trends">Trends</a> shows a strip of your days. It's only a record: it doesn't change streaks or plans, and nobody else sees it.</li>
      <li><a href="/summary">Summary &amp; journal</a> shows a day at a glance: planned vs. done, what was carried over or missed, routines and streaks, events, focus time and what you tracked. Write your reflection there (or in the planner's first step); it saves as you type. The month calendar lets you browse past days.</li>
      <li><a href="/trends">Trends</a> charts each metric over a week, month or year, and your mood next to how many routines you did.</li>
      <li>Weight is shown in kg or lb (Settings → Tracking → Units). A reminder time per metric nudges you if you haven't logged it by then.</li>
      <li>Export: CSV per metric, or all your data as JSON. Import past values from a CSV of <code>date,value</code>.</li>
      <li>Your journal and tracking are private: nobody else sees them, not even people in your groups.</li>
    </ul>
  </section>

  <section id="goals">
    <h2><Icon name="flag" size={18} /> Long-term goals</h2>
    <p>
      <a href="/goals">Goals</a> are the bigger things you're working towards (“Run a half marathon”, “Finish the
      renovation”). Give one a target date, break it into milestones, and link the projects and tasks that move it
      forward: progress fills up as milestones and linked tasks get done (tasks in subprojects count too). You can also
      set the progress by hand.
    </p>
    <ul>
      <li>
        <strong>Goals within goals.</strong> A big goal can have smaller ones below it: “Have a good life” → “Earn good
        money” and “Have good health”. Use <em>Add sub-goal</em> on a goal, or pick where a goal belongs with
        <em>Under</em>; the arrow next to a goal hides or shows what's below it. Its progress is the average of its parts:
        its own milestones and linked work (together as one part), each attached routine, and each goal below it (an
        achieved one counts as done; dropped ones and rules don't count). Deleting a goal moves what's below it up a level.
      </li>
      <li>
        <strong>Routines</strong> can be attached to a goal (“Go running 3× a week” under “Have good health”). Each counts
        with its share of done runs over the last four weeks: done ÷ (done + missed); skipped ones don't count.
      </li>
      <li>
        Link work from where it lives, too: the <em>Goals</em> field in a task, in a routine, and in a project's menu adds
        it to a goal or takes it off again.
      </li>
      <li>Once a week (or month; choose on the Goals page) the Today view invites you to the <a href="/review">review</a>, a short walk through six steps: the week in numbers; <strong>loose ends</strong> (overdue tasks, ones carried over again and again, and ones untouched for three weeks) to plan or let go; what you're <strong>waiting</strong> for; <strong>projects</strong> with nothing to do next (add a next step or archive them) and ideas to start or drop; a note on each <strong>goal</strong> (with your rules as a reminder); and a look at the coming week, with the week planner one click away. Finishing records it until the next one. Notes are kept with the goal.</li>
      <li>Goals are yours unless you share one with a group, like a project. Goals below a shared goal are shared with it; moving a goal under a shared one shares it with that group.</li>
    </ul>
    <p>
      <strong>Habits.</strong> Some goals aren't reached once but kept up: “no sweets today”, “walk 30 minutes”, “no phone
      after 22:00”. Choose <em>Habit</em> when you add one, from today (or another day) and for good or until a date;
      have as many as you like. Each day, the <em>Track</em> card on Today (and the reflection in Summary &amp; journal
      and the evening planning) asks <em>Did you manage?</em>: yes, partly or no, with a short note if you want (tap the
      answer again to clear it); the 🔥 next to it is how many days in a row you've managed. The Goals page shows your
      streak and best streak with the last four weeks as a chain of days, this week's days, and the share of good days
      over the last four weeks (partly counts half). In the weekly review each habit shows the week's days and suggests
      a verdict from them; change it if the week felt different, and add a note. A shared habit is answered by each
      member for themselves.
    </p>
    <p>
      <strong>Rules.</strong> Some things are less a daily question than a rule for yourself: “eat less junk”, “no
      screens after 22:00”. Add them on the <a href="/rules">Rules</a> page (or with <em>Add rule</em> on a goal), from
      today or another day, for good or until a date, with a note on why and what counts. Rules have no daily question
      and no progress: they show under their goal on the Goals page (put one under a goal with <em>Under the goal</em>)
      and as a reminder in the weekly review. When you're done with one, mark it <em>kept</em> or drop it.
    </p>
  </section>

  <section id="occasions">
    <h2><Icon name="gift" size={18} /> Namedays and birthdays</h2>
    <p>
      <a href="/occasions">Namedays &amp; birthdays</a> holds the nameday calendar (shared by everyone on this server) and
      your own list of people. Search for a name (accents are optional: “tonu” finds Tõnu) and press <em>Add</em>, or add
      someone with just a birthday.
    </p>
    <ul>
      <li>A week ahead, tasks appear in your inbox, each due on its day. By default, birthdays get “Buy a present” two days before and “Wish them a happy birthday” on the day (which waits until the present is bought); namedays get a greeting on the day.</li>
      <li>Change the steps under <em>What gets added</em>: titles (<code>{'{name}'}</code> becomes the person's name), how many days before, the task type, and whether a step waits for the previous one.</li>
      <li>The day view and the agenda show each day's namedays, with your people highlighted.</li>
      <li>Admins can re-download the official Estonian list or upload another country's list.</li>
    </ul>
  </section>

  <section id="desktop">
    <h2><Icon name="bolt" size={18} /> Desktop app (Linux)</h2>
    <p>The desktop app is Streamline in its own window. It stays in the tray when you close the window, can start when you log in (Settings → Desktop app), and works offline. On first start it asks how to use it:</p>
    <ul>
      <li><strong>Connect to a server</strong>: your household's Streamline server, the address you open in the browser. You sign in once; the computer keeps its own key in the system keyring. Changes made offline are sent when the server is back.</li>
      <li><strong>This computer only</strong>: Streamline runs inside the app and keeps your data on this computer, for when there's no server, say just a laptop. Routines, the end of the day and reminders run while the app is running (keep it in the tray). Backups are made daily into the data folder.</li>
    </ul>
    <p>
      <strong>Moving to a server later</strong>: quit the app, copy the data folder (Settings → Desktop app → Open the data folder) to the new
      server as its <code>data</code> folder <em>before</em> starting the server for the first time, then start it and connect the app to it
      (“Use a server instead”). Your account there is called <code>me</code>: set its password first, in Settings → Desktop app.
      Merging into a server that already has your data isn't supported.
    </p>
  </section>

  <section id="android">
    <h2><Icon name="bolt" size={18} /> Android app</h2>
    <p>
      The Android app is Streamline in its own app on your phone, connected to your household's server. On first start, enter the
      server's address (the one you open in the browser) and sign in once; the phone then keeps its own key, listed under API
      tokens (Settings → Account), and signing out removes it.
    </p>
    <ul>
      <li>It needs the server: without a connection, changes aren't kept (as in the browser). Working offline may come later.</li>
      <li>Reminders and other notifications show as phone notifications while the app runs, also in the background until Android stops it. To get them even when it's closed, install Streamline from the browser instead (below), which uses push notifications.</li>
      <li>Exports and backups can't be downloaded in the app yet; use the browser for those.</li>
    </ul>
  </section>

  <section id="install">
    <h2><Icon name="bolt" size={18} /> Install on your phone, notifications</h2>
    <p>
      When Streamline is opened over HTTPS you can put it on your home screen: on an <strong>iPhone</strong>, open it in
      Safari and tap <em>Share → Add to Home Screen</em>; on Android, use the browser's <em>Install app</em>. It then opens
      full screen like any app, and shows the data it last loaded when you're offline.
    </p>
    <ul>
      <li><strong>Notifications</strong>: in <a href="/settings">Settings → Notifications</a>, tap <em>Turn on</em> on each device (on iPhone, from the home-screen app). You then get planning reminders, overlap warnings and the like even when Streamline is closed. Choose which kinds there too.</li>
      <li>Without HTTPS, everything else works in the browser as usual; the <a href="https://ntfy.sh">ntfy</a> app can still deliver notifications (Settings → Notifications).</li>
      <li><strong>Morning digest</strong>: pick a time in <a href="/settings#notifications">Settings → Notifications</a> and you get one message each morning with the day ahead: things at set times, what's planned, what's due or overdue, and waiting items to check on. It comes through the same channels as other notifications (in the app, push, ntfy); leave the time empty to turn it off. <em>Preview</em> shows what today's says.</li>
    </ul>
  </section>

  <section id="soon">
    <h2>Coming later</h2>
    <p class="muted">Planned, roughly in this order:</p>
    <ul>
      <li>A shopping-list and meal-plan link with Mealie, and printable day sheets.</li>
      <li>Writing planned time blocks back to your calendar.</li>
    </ul>
  </section>
</article>

<style>
  article {
    max-width: 680px;
  }
  h1 {
    font-size: 28px;
    font-weight: 750;
    letter-spacing: -0.02em;
  }
  .lead {
    margin: 4px 0 16px;
  }
  .tour-btn {
    margin-bottom: 14px;
  }
  .toc {
    display: flex;
    flex-direction: column;
    padding: 8px;
    margin-bottom: 8px;
  }
  .toc a {
    padding: 8px 10px;
    border-radius: 8px;
    color: var(--accent);
    font-weight: 550;
  }
  .toc a:hover {
    background: var(--surface-2);
  }
  section {
    padding-top: 24px;
    scroll-margin-top: 16px;
  }
  h2 {
    font-size: 19px;
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
  }
  p,
  li,
  dd {
    line-height: 1.55;
  }
  ul,
  ol {
    padding-left: 20px;
  }
  li {
    margin: 4px 0;
  }
  li :global(svg),
  dd :global(svg),
  p :global(svg) {
    vertical-align: -2px;
  }
  dt {
    font-weight: 650;
    margin-top: 10px;
  }
  dd {
    margin: 2px 0 0;
  }
  a {
    color: var(--accent);
  }
  kbd,
  code {
    font-size: 12px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 1px 5px;
  }
</style>
