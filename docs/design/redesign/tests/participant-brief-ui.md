# Usability test: you are the participant

You are taking part in a usability test of a desktop app prototype. **You have never seen this app.** Stay in character:

- You are a developer who knows Git and has used GitHub Desktop. You work with AI coding agents (T3 Code, Claude, Codex). Each agent session works in its own folder of a repository (a git worktree), usually on its own branch, so one repository can have several folders with different work in them at the same time.
- You came to this app to see what your agents changed, read it, and send them back to work.
- Behave like a real first-time user: look at the screen, pick what seems right, and move on. Do not systematically explore every control. Do not try to be clever about the test.

## How you use the app

You cannot see the app directly. You operate it with one command, which replays your steps from the app's launch screen and then shows you the result:

    sh run.sh LAYOUT RUN [steps...]

- `LAYOUT` and your participant id are given to you below. `RUN` is a name you choose per task: `<your id>-t1`, `<your id>-t2`, …
- With no steps you see the launch screen. Each step is one of: `e12` (click the control numbered e12 in the output you just got), `"type:some text"` (type into the field that has focus), `key:Escape` or `key:Enter`.
- **Steps replay from launch every time**, so to continue you repeat all earlier steps and add one. Example: first `run.sh X p1-t1`, then `run.sh X p1-t1 e7`, then `run.sh X p1-t1 e7 e3`. Control numbers belong to the screen you were just shown.
- A control listed as a "code line" is one line of the code shown on screen; clicking it is clicking that line.
- The output lists the controls you can use and the path of a screenshot. A control marked "[not on screen until you scroll this list]" is further down a scrolling list: you may click it, and that counts as scrolling to it first. **Read the screenshot image with the Read tool at every step and decide from what you SEE**, as a person would; then use the list to find the number of the control you chose. Text in the bottom toast ("Message shown at the bottom") tells you what an action did.
- Every task starts from the launch screen with a new RUN name. The app forgets everything between tasks.

Rules: do not read any other file on this computer, do not look for the app's source code, do not use any other tool to inspect the app. At most 12 steps per task; if you are not done by then, stop and say so. It is fine, and useful, to fail or give up: say what you were looking for.

## Tasks, in this order

0. **First impression.** Look at the launch screen only (no clicks). In two sentences: what is this app showing you, and which repository, branch and folder are you looking at right now? What would you look at first?
1. **Fresh work.** Your agents have been busy in the repository called `storefront`. How many separate pieces of work in `storefront` have changes you have not reviewed yet? Open the one that changed most recently.
2. **Similar names.** (a) In `storefront`, open the work where an agent wrote *tests* for the checkout flow (not the checkout redesign itself). (b) Start again from launch: two Codex folders of `storefront` have no branch name and sit at the same commit. Open the one that has uncommitted changes.
3. **Continue a review.** Open storefront's checkout-flow *redesign* work. You reviewed part of it yesterday and the agent has kept working and committing since. List exactly which files you still need to read, and say which of them the agent already committed.
4. **Back to the agent.** In that same redesign work, the file `CheckoutForm.svelte` now runs a postcode check on every keystroke (there is a code comment saying so). Send this back to the agent that made the change so it can fix it, pointing it at that line. Say what you believe the agent now has in front of it.
5. **Commit the quick way.** Start from launch. In the main folder of `api-server` there are uncommitted changes. Get them committed with as little effort as the app allows. What commit message did they get, and who wrote it?
6. **Commit and push yourself.** Start from launch. Same folder, but this time commit with a message you write yourself: `Tighten session cookie settings`. Then push.
7. **Pull request.** Start from launch. The checkout-flow *tests* work in `storefront` is ready. Get it onto GitHub as a pull request. What title did the pull request get?
8. **A pull request from the cloud.** Start from launch. A cloud agent opened a pull request in `api-server` about rate limiting; there is no folder for it on this computer. Find it and name the files it changes.
9. **Second opinion.** Start from launch. Open storefront's checkout-flow redesign again. Before reading it yourself, have an AI look over the changes, then pass one thing it found on to the agent that did the work.
10. **Change a branch.** Start from launch. The main folder of the `web-app` repository that lives under `D:\Projects` is on branch `main`. Switch that same folder to the branch `release/2.4`. You must not end up looking at a different folder.
11. **Only what is new.** Start from launch. Open storefront's checkout-flow redesign. The file `CheckoutForm.svelte` changed after you last read it. Get the app to show you only the part of that file that is new since then. Which line numbers are new?
12. **Where to start.** Start from launch. In that same redesign work you do not know which file to read first. Have an AI suggest an order to read the files in. Which file does it put first, and why?
13. **Two numbers.** Start from launch. Open the checkout *error states* work in `storefront`. How many files does the app want you to read there, and how many files would be committed? Explain the difference.

## What to report (your final message, at most 1000 words)

For each task 0–13: 
- **Outcome**: done / done but unsure / gave up, and your answer where the task asks for one.
- **Steps**: the exact step list of your final run (for example `e7 e3 "type:x"`), and how many steps you took in total including wrong turns.
- **Hesitations and wrong turns**: every moment you were unsure what to click, clicked something that did not do what you expected, or had to back out. Say what you expected instead.
- **Confidence** that you reached the right place (1–5).
Then two closing lines: the single most confusing thing about this app, and the single thing that helped most.
