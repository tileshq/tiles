----------------------------- MODULE Pipe -----------------------------
(***************************************************************************)
(* The composed screen's frame model (ADR-100): the wrapper's loop         *)
(* (crates/tiles-cli/src/wrap/compose/mod.rs: `run`, `typed`, `pass`), the *)
(* pipe (crates/tiles-term/src/compose/pipe.rs: `Pipe`) and the scene's    *)
(* hold, settle, reveal, entrance, kept room and early card                *)
(* (compose/scene.rs: `Scene::arrange`), against a harness that types its  *)
(* blocks a row at a time inside or outside its synchronized updates, a    *)
(* person who types, scrolls and interrupts, and a terminal that shows the *)
(* last frame it read whole.                                               *)
(*                                                                         *)
(* One action is one step of the loop run to its end, or one thing outside *)
(* it. The loop is single-threaded: while it writes a frame or a picture   *)
(* it does nothing but take the person's keys between two 8 KB slices      *)
(* (`in_slices`), and the harness's output waits for it. The terminal      *)
(* shows a frame once all of it has landed: each frame is one synchronized *)
(* update.                                                                 *)
(*                                                                         *)
(* A screen is told by its blocks: how many rows of each the harness has   *)
(* typed and how many lines it has written under each. A frame is told by  *)
(* what each block's place shows (nothing, the conversation held without   *)
(* it, blank rows, or its card) and how many lines under it show. Where    *)
(* the code reads geometry (a dialog over the rows, a block that fills the *)
(* view, a screen laid out anew, room that opens, a plan of the block's    *)
(* end), the model chooses, every way, in each frame.                      *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS
    N,        \* blocks in the harness's reply, typed in order
    Rows,     \* rows of each block
    Lines,    \* lines the harness writes under each block once it is whole
    Early,    \* cards may show ahead of their block's last row (TILES_COMPOSE_EARLY)
    Ends,     \* the session may stop, end, fail or be killed
    Main,     \* the harness is on its main screen
    Resizes,  \* the most times the window changes size
    Bug       \* "none", or a broken variant that `check.sh mutants` checks fails

Blocks == 1..N
Is(b) == Bug = b

Shows == {"none", "held", "blank", "card"}
Lives == {"composed", "stopping", "stopped", "painter", "over", "killed"}
Fates == {"open", "cut", "reserved", "done"}
Ents == {"no", "on", "over"}
\* What the person sends: a key, a paste or a click for the harness; Esc or
\* Ctrl-C; or Tiles' own wheel, up or down. "waits": bytes for the harness
\* the loop has taken, which wait for a frame kept back (Input::wait).
Keys == {"key", "esc", "up", "down"}
ToHarness == {"key", "esc"}
Sends == ToHarness \cup {"waits"}

VARIABLES
    mem,    \* the harness's screen in the memory terminal, and its update
    grid,   \* Body::grid: the screen the pipe last read
    dirty,  \* Body::dirty: the memory terminal changed since `grid` was read
    ready,  \* Body::ready, and the scene's wakes: a frame is due
    size,   \* Body::size: the terminal's size, one of two
    rz,     \* resizes so far
    sc,     \* the scene, with its clocks
    pp,     \* the pipe's pictures, its view over a held screen, the frame it keeps back
    out,    \* a write in progress: a frame or a picture, in slices
    term,   \* the frame the terminal shows
    pics,   \* the cards' pictures the terminal holds
    modes,  \* modes set on the terminal (the ledger's, and Tiles' own)
    alt,    \* the terminal is on the alternate screen Tiles took
    key,    \* what the person sent that the loop has not taken yet
    life,   \* the session
    ever,   \* cards the terminal has shown in this session (a history)
    made    \* what the last frame the pipe made breaks, if anything (a history)

vars == <<mem, grid, dirty, ready, size, rz, sc, pp, out, term, pics, modes, alt,
          key, life, ever, made>>

(***************************************************************************)
(* Frames.                                                                 *)
(***************************************************************************)
\* What a frame shows: each block's place and the lines under it; whether it
\* shows rows of a screen the harness had half drawn (`torn`); whether it
\* holds lines under a whole block back (`settle`); whether the person's
\* view is scrolled up (`up`); `drawn` is FALSE for a screen no frame has
\* drawn yet, as after the session takes the terminal back. A terminal
\* blanked by a stop or `fg` still lacks the lines the frame it showed last
\* held back: Gone keeps its `settle`.
Blank == [show |-> [b \in Blocks |-> "none"], under |-> [b \in Blocks |-> 0],
          torn |-> FALSE, settle |-> FALSE, up |-> FALSE, drawn |-> FALSE]

CardsOf(f) == {b \in Blocks : f.show[b] = "card"}
Gone(f) == [Blank EXCEPT !.settle = f.settle]

NoOut == [kind |-> "none", f |-> Blank, carry |-> {}]

\* The screen as read: Body::read. `upd` is Grid::in_update; `up`, the
\* memory's view scrolled up.
ReadOf(m, sz) == [typed |-> m.typed, under |-> m.under, upd |-> m.upd,
                  half |-> m.half, up |-> m.up, size |-> sz]
Read(sz) == ReadOf(mem, sz)

\* A screen read inside the harness's update, after it wrote a part of it.
Torn(g) == g.upd /\ g.half

\* The snapshot (Scene::before): what of each block it holds.
Snap(g) == [rows |-> g.typed, under |-> g.under, torn |-> Torn(g)]
Without(g, h) ==
    [rows |-> [b \in Blocks |-> IF b = h THEN 0 ELSE g.typed[b]],
     under |-> [b \in Blocks |-> IF b = h THEN 0 ELSE g.under[b]],
     torn |-> Torn(g)]

(***************************************************************************)
(* The scene (scene.rs).                                                   *)
(***************************************************************************)
\* `still` the block held (Scene::still), `stood` the last frame was its held
\* grid (Scene::standing), `stop` the person sent Esc or Ctrl-C in it or in
\* the card shown ahead, `resized` (Still::resized), `whole` its settle
\* began (Still::whole), `tch` a key since the settle or the tail began
\* (Scene::touched), `fate` let go as typed, reserved blank, or revealed
\* (Scene::cut, reserved, done), `ent` the entrance (Scene::entering,
\* entered), `ahead` the card shown ahead, `refused`, `tail` (Scene::tail),
\* `snap` and `hasSnap` (Scene::before), `settles` (Scene::settles),
\* `opening` (Scene::opening, the room kept). The clocks, each over once
\* its time has come: `holdOver` (MOST, STEADY, LONGEST, STALL,
\* TEXT_UNDER), `stopOver` (INTERRUPTED), `settleOver` (SETTLE, TURN),
\* `entOver` (the entrance's length), `spaceOver` (SPACE).
SceneInit ==
    [still |-> 0, stood |-> FALSE, stop |-> FALSE, stopOver |-> FALSE,
     resized |-> FALSE, whole |-> FALSE, tch |-> FALSE, holdOver |-> FALSE,
     settleOver |-> FALSE, fate |-> [b \in Blocks |-> "open"],
     ent |-> [b \in Blocks |-> "no"], entOver |-> [b \in Blocks |-> FALSE],
     ahead |-> 0, refused |-> {}, tail |-> 0,
     snap |-> [rows |-> [b \in Blocks |-> 0], under |-> [b \in Blocks |-> 0],
               torn |-> FALSE],
     hasSnap |-> FALSE, settles |-> FALSE, opening |-> FALSE, spaceOver |-> FALSE]

\* Scene::show_moved: how block b with `rows` of its rows shows, `hid` the
\* block held in the harness's own view, `cached` the cards in the cache.
ShowOf(s, rows, hid, b, cached) ==
    IF rows = 0 THEN "none"
    ELSE IF b \notin cached THEN "blank"
    ELSE IF hid = b THEN "blank"
    ELSE IF rows < Rows /\ (s.still = b \/ s.fate[b] = "reserved") THEN "blank"
    ELSE "card"

\* The harness's own grid.
LiveF(s, g, hid, cached) ==
    [show |-> [b \in Blocks |-> ShowOf(s, g.typed[b], hid, b, cached)],
     under |-> g.under, torn |-> Torn(g), settle |-> FALSE, up |-> g.up,
     drawn |-> TRUE]

\* The harness's own grid in a view the person scrolled up (Scene::show
\* with `up`): the block being typed at the end of the harness's own screen
\* (Body::read), its last row not yet there, has no hold on it there, but
\* will have one at the screen's end, so it is blank, unless it was let go or
\* its card is shown ahead. So is the block held there, whole or not, while
\* it is on the harness's screen, which is revealed there (a held block
\* scrolled off that screen is left out, as `away` is). A whole block the
\* view's edge cuts is not blank.
UpF(s, g, cached) ==
    LET f == LiveF(s, g, 0, cached)
        typing(b) == /\ 0 < g.typed[b] /\ g.typed[b] < Rows /\ s.fate[b] = "open"
                     /\ s.ahead # b /\ ~Is("up-shows-typed")
        held(b) == s.still = b /\ ~Is("up-shows-held")
    IN [f EXCEPT !.show = [b \in Blocks |-> IF typing(b) \/ held(b) THEN "blank"
                                            ELSE f.show[b]]]

\* A grid built over the snapshot (scene.rs `build`): the conversation as it
\* stood. Block h's place is not shown; `lines` when h is whole and the
\* lines under it are held with it, or a tail holds lines.
SnapF(s, h, torn, lines, cached) ==
    [show |-> [b \in Blocks |->
                 IF b = h THEN "held" ELSE ShowOf(s, s.snap.rows[b], 0, b, cached)],
     under |-> [b \in Blocks |-> IF b = h THEN 0 ELSE s.snap.under[b]],
     torn |-> torn, settle |-> lines, up |-> FALSE, drawn |-> TRUE]

\* Scene::begin: a hold begins.
Begin(s, h) ==
    [s EXCEPT !.still = h, !.stop = FALSE, !.stopOver = FALSE,
              !.holdOver = FALSE, !.whole = FALSE, !.resized = FALSE,
              !.settleOver = FALSE, !.tch = FALSE]

\* The hold is over (Scene::still is None); the card shown ahead's clocks,
\* and the tail's, stay.
Unhold(s) ==
    [s EXCEPT !.still = 0, !.whole = FALSE, !.resized = FALSE,
              !.stop = IF s.ahead # 0 THEN @ ELSE FALSE,
              !.stopOver = IF s.ahead # 0 THEN @ ELSE FALSE,
              !.holdOver = IF s.ahead # 0 THEN @ ELSE FALSE,
              !.settleOver = IF s.tail # 0 THEN @ ELSE FALSE,
              !.tch = IF s.tail # 0 THEN @ ELSE FALSE]

\* Scene::interrupt: Esc or Ctrl-C.
Interrupt(s) ==
    LET on == s.still # 0 \/ s.ahead # 0
    IN [s EXCEPT !.stop = on \/ @,
                 !.stopOver = IF on /\ ~s.stop THEN FALSE ELSE @,
                 !.fate = [b \in Blocks |-> IF s.fate[b] = "reserved" THEN "cut"
                                            ELSE s.fate[b]]]

\* Scene::touched: a key, a paste or a click. Only one after a settle or a
\* tail began ends it.
Touched(s) == IF s.whole \/ s.tail # 0 THEN [s EXCEPT !.tch = TRUE] ELSE s

\* Scene::reveal for a whole block h that the hold's own grid gave up or let
\* go: its entrance starts, unless it was let go as typed.
LateReveal(s, h) ==
    [s EXCEPT !.fate[h] = "done",
              !.ent[h] = IF s.ent[h] = "no" \/ Is("enter-twice")
                         THEN (IF s.fate[h] = "cut" THEN "over" ELSE "on") ELSE @,
              !.entOver[h] = IF s.ent[h] = "no" \/ Is("enter-twice") THEN FALSE ELSE @]

\* Scene::arrange for the grid `g` (frame::compose), and what the frame shows.
\* The geometry the code reads, chosen: `cover`, the held block's rows are
\* wheeled out of the harness's view, or a dialog or a notice stands over
\* them (`w.scrolled || covered || carried`); `geo`, the block's place is
\* the conversation's whole view (`Still::fills`), or after a resize it
\* would open blank over half the view or more, or in a settle or a tail the
\* harness laid its screen out anew (`moved`, `carried`); `room`, blank rows
\* opened with text over them (`hold_space` finds a run); `plan`, a card
\* shown ahead is planned ("ok"), waits for its plan to be borne out
\* ("wait"), or cannot be ("refuse").
Arrange(s0, g, cover, geo, room, plan, cached) ==
  LET acted == s0.stop \/ (s0.whole /\ s0.tch)
      untilOver == IF s0.whole THEN s0.settleOver
                   ELSE s0.holdOver \/ (s0.stop /\ s0.stopOver)
      \* A hold stands on its held grid of this size (Still::until).
      stands == s0.still # 0 /\ s0.stood /\ s0.hasSnap /\ ~acted /\ ~untilOver
      \* Entrances whose length is over end (`entering.retain`).
      ended(b) == s0.ent[b] = "on" /\ s0.entOver[b] /\ ~Is("entrance-without-end")
      s1 == [s0 EXCEPT !.ent = [b \in Blocks |-> IF ended(b) THEN "over" ELSE s0.ent[b]],
                       !.entOver = [b \in Blocks |-> IF ended(b) THEN FALSE ELSE s0.entOver[b]]]
      \* Scene::torn: a screen read inside the harness's update while a hold
      \* stands shows the held grid again.
      torn == stands /\ g.upd /\ ~g.up /\ ~Is("no-torn")
      fTorn == SnapF(s1, s0.still, s0.snap.torn, s0.whole, cached)
      \* Scene::arrange from here.
      s2 == [s1 EXCEPT !.settles = FALSE, !.stood = FALSE]
      \* The person reads above: the harness's grid, nothing typed in view.
      fUp == UpF(s2, g, cached)
      \* Scene::growing: the block being typed, unless it was let go. A
      \* block whose card is not known is typed too where a half-typed row
      \* stands under it, which the model does not tell apart.
      typing == {b \in Blocks : 0 < g.typed[b] /\ g.typed[b] < Rows /\ s2.fate[b] = "open"}
      gid == IF typing = {} THEN 0 ELSE CHOOSE b \in typing : TRUE
      \* Scene::settling: the held block, whole, while the lines under it settle.
      sid == IF /\ gid = 0 /\ s2.still # 0 /\ g.typed[s2.still] = Rows
                /\ s2.still \in cached /\ s2.hasSnap
             THEN s2.still ELSE 0
      s3 == IF sid # 0 /\ ~s2.whole
            THEN [s2 EXCEPT !.whole = TRUE, !.tch = FALSE, !.settleOver = FALSE]
            ELSE s2
      settling == sid # 0 /\ ~s3.tch /\ (~s3.settleOver \/ Is("settle-without-end"))
      s4 == IF settling THEN [s3 EXCEPT !.settles = TRUE] ELSE s3
      grId == IF gid # 0 THEN gid ELSE IF settling THEN sid ELSE 0
      grWhole == gid = 0 /\ settling
      \* Scene::reveal.
      wasHeld(b) == s4.fate[b] = "reserved" \/ (s4.still = b /\ grId # b)
      rv == {b \in Blocks : /\ g.typed[b] = Rows /\ b \in cached
                            /\ ~(grWhole /\ grId = b)
                            /\ (s4.fate[b] # "done" \/ wasHeld(b))}
      fromHeld == {b \in rv : wasHeld(b)}
      revealed == fromHeld # {}
      starts(b) == b \in rv /\ (s4.ent[b] = "no" \/ Is("enter-twice"))
      s5 == [s4 EXCEPT
               !.fate = [b \in Blocks |-> IF b \in rv THEN "done" ELSE s4.fate[b]],
               !.ent = [b \in Blocks |->
                          IF starts(b) THEN (IF s4.fate[b] = "cut" THEN "over" ELSE "on")
                          ELSE s4.ent[b]],
               !.entOver = [b \in Blocks |-> IF starts(b) THEN FALSE ELSE s4.entOver[b]]]
      \* A card shown ahead whose block has ended, or another begun: its tail.
      aOver == s5.ahead # 0 /\ (g.typed[s5.ahead] = Rows \/ (grId # 0 /\ grId # s5.ahead))
      s6 == IF aOver
            THEN [s5 EXCEPT !.ahead = 0, !.tail = s5.ahead, !.settleOver = FALSE,
                            !.tch = FALSE, !.stop = FALSE, !.stopOver = FALSE,
                            !.holdOver = FALSE]
            ELSE s5
      \* Scene::hold_tail: lines new under a card shown ahead settle.
      t == s6.tail
      tailCan == grId = 0 /\ t # 0 /\ ~s6.tch /\ s6.hasSnap
                 /\ (~s6.settleOver \/ Is("settle-without-end"))
      tailOn == tailCan /\ g.under[t] > 0 /\ ~geo
      tailWaits == tailCan /\ g.under[t] = 0
      s7 == IF grId = 0 /\ t # 0 /\ ~tailOn /\ ~tailWaits
            THEN [s6 EXCEPT !.tail = 0, !.settleOver = FALSE, !.tch = FALSE]
            ELSE s6
      fTail == SnapF(s7, 0, Torn(g) \/ s7.snap.torn, TRUE, cached)
      sTail == [s7 EXCEPT !.settles = TRUE, !.snap.torn = fTail.torn]
      \* Scene::show_ahead and first_ahead.
      aAsk == Early /\ gid # 0 /\ gid \notin s7.refused /\ gid \in cached
      aGoes == aAsk /\ s7.ahead = gid
      aStops == aGoes /\ ((s7.holdOver /\ ~Is("hold-without-end")) \/ (s7.stop /\ s7.stopOver))
      aFirst == aAsk /\ s7.ahead # gid /\ plan = "ok"
      s8 == CASE aStops ->
                   [s7 EXCEPT !.ahead = 0, !.fate[gid] = "cut", !.stop = FALSE,
                              !.stopOver = FALSE, !.holdOver = FALSE]
              [] aAsk /\ s7.ahead # gid /\ plan = "refuse" ->
                   [s7 EXCEPT !.refused = @ \cup {gid}]
              [] aFirst ->
                   [s7 EXCEPT !.ahead = gid, !.still = 0, !.stop = FALSE,
                              !.stopOver = FALSE, !.holdOver = FALSE, !.whole = FALSE,
                              !.resized = FALSE,
                              !.ent[gid] = IF s7.ent[gid] = "no" THEN "on" ELSE @,
                              !.entOver[gid] = IF s7.ent[gid] = "no" THEN FALSE ELSE @]
              [] OTHER -> s7
      aShows == (aGoes /\ ~aStops) \/ aFirst
      fAhead == LiveF(s8, g, 0, cached)
      sAhead == [s8 EXCEPT !.snap = Snap(g), !.hasSnap = TRUE]
      \* Scene::hold for the block typed, or settling, unless it was let go.
      h == IF grId # 0 /\ ~aShows /\ s8.fate[grId] = "open" THEN grId ELSE 0
      \* A block held or reserved is revealed while the next is typed: the
      \* hold begins again on this grid without the next one (`revealed`
      \* in Scene::arrange). So too where a block comes whole in the frame
      \* in which the next one's hold begins. Any other block revealed while
      \* the next is held leaves the hold as it is, its Esc, resize, settle
      \* and key with it: the code's held grid shows the conversation above
      \* the held block as it stands, its rows taken from the live grid
      \* where they fit (`Keys::fit`, `order`, `build` with `From::Live`).
      restart == h # 0 /\ (revealed \/ (rv # {} /\ s8.still # h))
      s9 == IF Is("no-reveal-snapshot") THEN s8
            ELSE IF restart
            THEN [s8 EXCEPT !.still = 0, !.snap = Without(g, h), !.hasSnap = TRUE]
            ELSE IF h # 0 /\ rv # {}
            THEN [s8 EXCEPT !.snap = Without(g, h), !.hasSnap = TRUE]
            ELSE s8
      new == h # 0 /\ s9.still # h
      \* Nothing to stand still on: given up.
      noGround == new /\ ~s9.hasSnap
      \* A hold begun again on a block that settles settles on: its settle
      \* starts in the next frame (Scene::settling with `whole` None), at
      \* the moment of a key passed then (Pipe::touched before Pipe::frame),
      \* so a key after this frame ends it.
      s10 == IF new /\ ~noGround THEN [Begin(s9, h) EXCEPT !.whole = grWhole] ELSE s9
      s11 == IF h # 0 /\ ~noGround /\ ~s10.hasSnap
             THEN [s10 EXCEPT !.snap = Without(g, h), !.hasSnap = TRUE]
             ELSE s10
      holding == h # 0 /\ ~noGround
      due == holding /\ ~grWhole
             /\ ((s11.holdOver /\ ~Is("hold-without-end")) \/ (s11.stop /\ s11.stopOver))
      over == s11.holdOver /\ ~(s11.stop /\ s11.stopOver)
      moved == holding /\ ~due /\ grWhole /\ geo
      hidden == holding /\ ~due /\ ~moved /\ cover
      asTyped == holding /\ ~due /\ ~moved /\ ~hidden /\ s11.resized /\ geo
      standing == holding /\ ~due /\ ~moved /\ ~hidden /\ ~asTyped
      fHidden == LiveF(s11, g, h, cached)
      fStand == SnapF(s11, h, Torn(g) \/ s11.snap.torn, grWhole, cached)
      sStand == [s11 EXCEPT !.stood = TRUE, !.snap.torn = fStand.torn]
      \* Given up, let go, or revealed: what follows.
      sGone == CASE noGround -> [s9 EXCEPT !.fate[h] = "cut"]
                 [] due -> [Unhold(s11) EXCEPT
                              !.fate[h] = IF over /\ ~geo THEN "reserved" ELSE "cut"]
                 [] moved -> LateReveal(s11, h)
                 [] asTyped /\ grWhole -> LateReveal([Unhold(s11) EXCEPT !.fate[h] = "cut"], h)
                 [] asTyped -> [Unhold(s11) EXCEPT !.fate[h] = "cut"]
                 [] OTHER -> s8
      late == IF moved \/ (asTyped /\ grWhole) THEN {h} ELSE {}
      \* Scene::hold_space: while a card is in the cache and its block not
      \* seen, blank rows that open with text over them are not shown until
      \* SPACE has passed (the room kept). The grid shown is built from the
      \* harness's own rows in the snapshot's order, the room left out
      \* (`build` with `Words::still` or `Words::trimmed`): every block and
      \* line as it stands now. That grid is the snapshot from then on
      \* (`self.before`), so a hold that begins on it shows them.
      expected == \E b \in cached : g.typed[b] = 0
      unfinished == \E b \in Blocks : sGone.fate[b] = "cut" /\ 0 < g.typed[b] /\ g.typed[b] < Rows
      asks == ~revealed /\ late = {} /\ ~unfinished
      keeps == /\ asks /\ room /\ expected /\ sGone.still = 0 /\ sGone.hasSnap
               /\ ~(sGone.opening /\ sGone.spaceOver)
               /\ (g.typed # sGone.snap.rows \/ g.under # sGone.snap.under)
      roomTorn == Torn(g) \/ sGone.snap.torn
      sBuilt == IF Is("room-keeps-old") THEN sGone
                ELSE [sGone EXCEPT !.snap = [rows |-> g.typed, under |-> g.under,
                                             torn |-> roomTorn]]
      fRoom == SnapF(sBuilt, 0, roomTorn, FALSE, cached)
      sRoom == [sBuilt EXCEPT !.opening = TRUE,
                              !.spaceOver = IF sGone.opening THEN @ ELSE FALSE,
                              !.snap.torn = roomTorn]
      sAsked == IF asks THEN [sGone EXCEPT !.opening = FALSE, !.spaceOver = FALSE]
                ELSE sGone
      keepSnap == Is("stale-snapshot") /\ sAsked.hasSnap
      sLive == [Unhold(sAsked) EXCEPT !.snap = IF keepSnap THEN @ ELSE Snap(g),
                                      !.hasSnap = TRUE]
      fLive == LiveF(sLive, g, 0, cached)
      \* The frame and the scene after it.
      res == CASE torn -> [s |-> s1, f |-> fTorn]
               [] g.up -> [s |-> s2, f |-> fUp]
               [] tailOn -> [s |-> sTail, f |-> fTail]
               [] aShows -> [s |-> sAhead, f |-> fAhead]
               [] hidden -> [s |-> s11, f |-> fHidden]
               [] standing -> [s |-> sStand, f |-> fStand]
               [] keeps -> [s |-> sRoom, f |-> fRoom]
               [] OTHER -> [s |-> sLive, f |-> fLive]
      shownHeld == IF torn \/ g.up THEN {} ELSE fromHeld \cup late
  IN [s |-> res.s, f |-> res.f,
      made |-> [torn |-> stands /\ ~s0.snap.torn /\ res.f.torn /\ ~res.f.up,
                cardless |-> \E b \in shownHeld : res.f.show[b] # "card"]]

(***************************************************************************)
(* The pipe (pipe.rs).                                                     *)
(***************************************************************************)
\* Pipe::held: the harness holds its synchronized update, and SYNC_WAIT has
\* not passed.
Held == mem.upd /\ ~mem.sync
\* Pipe::stale: the last screen read is of another size than the terminal's.
Stale == grid.size # size
DirtyDue == dirty /\ (~mem.upd \/ mem.sync)
\* Pipe::due has come.
Due == IF pp.kept THEN pp.keptOver
       ELSE IF Stale THEN DirtyDue
       ELSE ready \/ DirtyDue

\* Pipe::holding: a key between two slices of a write waits for its end.
Holding == sc.settles \/ pp.owes \/ (pp.reveals /\ ~Is("keys-mid-reveal"))

\* Pipe::withholds: what the person sent waits, the loop free, while lines a
\* settle holds cannot be shown at once: the frame that shows them, or
\* still holds them, is kept back for a replaced picture, or the harness's
\* update holds a screen of another size, which no frame draws.
Withholds ==
    IF Is("keys-wait-holding") THEN Holding
    ELSE \/ pp.kept /\ (pp.reveals \/ sc.settles \/ pp.owes)
         \/ (sc.settles \/ pp.owes) /\ Held /\ Stale

Sizes == IF pp.holds THEN {"small", "sliced", "heavy"} ELSE {"small", "sliced"}
Plans == IF Early THEN {"ok", "wait", "refuse"} ELSE {"wait"}

\* Pipe::frame for the scene `s0`: the cards fresh in the cache prepared and
\* queued, the screen read unless the harness's update holds it, the scene
\* arranged; with the person's view over a held screen that no longer
\* stands, the memory's view scrolled instead and arranged again
\* (`over_held`); the queued pictures of the cards it shows put before it
\* (`uploads.of`); and a heavy frame kept back while a replaced picture
\* waits to be taken away.
\* `p0`, `m0`, `gr0` and `d0` are the pipe, the memory, the grid and `dirty`
\* as the key's own acts left them (Pipe::typed).
FrameAt(s0, p0, m0, gr0, d0, sz, cover, geo, room, plan) ==
  LET g0 == IF d0 /\ ~Held THEN ReadOf(m0, size) ELSE gr0
      p1 == [p0 EXCEPT !.sent = @ \cup p0.fresh, !.queued = @ \cup p0.fresh,
                       !.fresh = {}]
      r0 == Arrange(s0, g0, cover, geo, room, plan, p0.cached)
      letGo == p0.over /\ ~(r0.s.stood /\ r0.s.hasSnap)
      g == IF letGo THEN [ReadOf(m0, size) EXCEPT !.up = TRUE] ELSE g0
      r == IF letGo THEN Arrange(r0.s, g, cover, geo, room, plan, p0.cached) ELSE r0
      f == IF p0.over /\ ~letGo THEN [r.f EXCEPT !.up = TRUE] ELSE r.f
      shown == CardsOf(f)
      carry == IF Is("no-uploads-of") THEN {}
               ELSE shown \cap (p1.queued \cup (Blocks \ p1.sent))
      reveals == (s0.settles \/ p0.owes) /\ ~r.s.settles
      p2 == [p1 EXCEPT !.queued = IF Is("no-uploads-of") THEN @ ELSE @ \ shown,
                       !.sent = @ \cup shown, !.reveals = reveals, !.owes = FALSE,
                       !.over = @ /\ ~letGo]
      kept == p0.holds /\ sz = "heavy"
  IN [g |-> g, mem |-> [m0 EXCEPT !.up = @ \/ letGo],
      dirty |-> d0 /\ Held /\ ~letGo, s |-> r.s, f |-> f, carry |-> carry,
      made |-> r0.made, kept |-> kept,
      pp |-> IF kept
             THEN [p2 EXCEPT !.kept = TRUE, !.keptF = f, !.keptCarry = carry,
                             !.keptOver = FALSE]
             ELSE p2]

FrameOf(s0, sz, cover, geo, room, plan) ==
    FrameAt(s0, pp, mem, grid, dirty, sz, cover, geo, room, plan)

PpLeft == [pp EXCEPT !.kept = FALSE, !.keptF = Blank, !.keptCarry = {},
                     !.keptOver = FALSE, !.queued = {}, !.sent = {}, !.holds = FALSE]

Loop == life \in {"composed", "stopping"} /\ out.kind = "none"
Ticking == life \in {"composed", "stopping"}

Init ==
    /\ mem = [typed |-> [b \in Blocks |-> 0], under |-> [b \in Blocks |-> 0],
              upd |-> FALSE, half |-> FALSE, sync |-> FALSE, up |-> FALSE]
    /\ grid = [typed |-> [b \in Blocks |-> 0], under |-> [b \in Blocks |-> 0],
               upd |-> FALSE, half |-> FALSE, up |-> FALSE, size |-> 0]
    /\ dirty = TRUE /\ ready = FALSE /\ size = 0 /\ rz = 0
    /\ sc = SceneInit
    /\ pp = [kept |-> FALSE, keptF |-> Blank, keptCarry |-> {}, keptOver |-> FALSE,
             reveals |-> FALSE, owes |-> FALSE, queued |-> {}, sent |-> {}, cached |-> {},
             fresh |-> {}, holds |-> FALSE, over |-> FALSE]
    /\ out = NoOut /\ term = Blank /\ pics = {} /\ modes = TRUE /\ alt = TRUE
    /\ key = "none" /\ life = "composed" /\ ever = {}
    /\ made = [torn |-> FALSE, cardless |-> FALSE]

\* A frame the pipe made lands on the terminal.
Shown(f, carry) ==
    /\ term' = f /\ pics' = pics \cup carry /\ ever' = ever \cup CardsOf(f)

(***************************************************************************)
(* The loop's steps.                                                       *)
(***************************************************************************)
\* `run`: the frame that is due. A frame kept back goes once its picture's
\* time has come; a small one lands at once, a larger one in slices.
Frame ==
    /\ Loop /\ Due
    /\ IF pp.kept
       THEN /\ out' = [kind |-> "frame", f |-> pp.keptF, carry |-> pp.keptCarry]
            /\ pp' = [pp EXCEPT !.kept = FALSE, !.keptF = Blank, !.keptCarry = {},
                                !.keptOver = FALSE, !.holds = FALSE]
            /\ UNCHANGED <<mem, grid, dirty, ready, sc, term, pics, ever, made>>
       ELSE \E sz \in Sizes, cover \in BOOLEAN, geo \in BOOLEAN, room \in BOOLEAN,
               plan \in Plans :
            LET r == FrameOf(sc, sz, cover, geo, room, plan)
            IN /\ mem' = r.mem /\ grid' = r.g /\ dirty' = r.dirty /\ ready' = FALSE
               /\ sc' = r.s /\ pp' = r.pp /\ made' = r.made
               /\ IF r.kept
                  THEN out' = NoOut /\ UNCHANGED <<term, pics, ever>>
                  ELSE IF sz = "small"
                  THEN out' = NoOut /\ Shown(r.f, r.carry)
                  ELSE /\ out' = [kind |-> "frame", f |-> r.f, carry |-> r.carry]
                       /\ UNCHANGED <<term, pics, ever>>
    /\ UNCHANGED <<size, rz, modes, alt, key, life>>

\* The last slice of a write is in the terminal.
Land ==
    /\ Ticking /\ out.kind # "none"
    /\ out' = NoOut
    /\ IF out.kind = "frame"
       THEN Shown(out.f, out.carry)
       ELSE pics' = pics \cup out.carry /\ UNCHANGED <<term, ever>>
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, pp, modes, alt, key, life, made>>

\* `run`: a picture on its way goes between two frames (Pipe::sending).
Upload ==
    /\ Loop /\ pp.queued # {} /\ ~dirty /\ ~ready /\ ~pp.holds /\ ~pp.kept
    /\ \E c \in pp.queued :
         /\ out' = [kind |-> "upload", f |-> Blank, carry |-> {c}]
         /\ pp' = [pp EXCEPT !.queued = @ \ {c}]
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, term, pics, modes, alt,
                   key, life, ever, made>>

\* Input::take's acts for what the person sent (input.rs): Tiles' own wheel
\* scrolls (Pipe::scroll); a key brings the view back to its end
\* (Pipe::typed); Esc or Ctrl-C interrupts (Scene::interrupt). The memory is
\* read again at once unless the harness's update holds it.
ReadOrDirty(m) ==
    IF ~m.upd THEN /\ grid' = [Read(size) EXCEPT !.up = m.up] /\ dirty' = FALSE
                   /\ ready' = TRUE
              ELSE dirty' = TRUE /\ UNCHANGED <<grid, ready>>

Wheel(up) ==
    /\ key' = "none"
    /\ IF ~grid.up /\ (pp.over \/ (sc.stood /\ sc.hasSnap))
       THEN /\ pp' = [pp EXCEPT !.over = up]
            /\ ready' = TRUE /\ UNCHANGED <<mem, grid, dirty>>
       ELSE IF up \/ grid.up
       THEN /\ mem' = [mem EXCEPT !.up = up]
            /\ ReadOrDirty(mem')
            /\ UNCHANGED pp
       ELSE UNCHANGED <<mem, grid, dirty, ready, pp>>
    /\ UNCHANGED <<size, rz, sc, out, term, pics, modes, alt, life, ever, made>>

\* Pipe::typed: the view goes back to its end.
BackToEnd ==
    IF grid.up
    THEN /\ mem' = [mem EXCEPT !.up = FALSE] /\ ReadOrDirty(mem')
         /\ pp' = [pp EXCEPT !.over = FALSE]
    ELSE /\ pp' = [pp EXCEPT !.over = FALSE]
         /\ ready' = (ready \/ pp.over) /\ UNCHANGED <<mem, grid, dirty>>

\* `typed` with the screen (`show` is Some) and `pass`: what the person sent
\* waits while lines held under a block cannot be shown at once; bytes that
\* waited go first, through `pass` again. A key, where a settle holds lines
\* or a stop dropped the frame that showed them (Reveal::Owes), is preceded
\* by the frame that shows them (Pipe::touched, Pipe::frame); where that
\* frame is kept back, the key's bytes wait for it (Input::wait). A key
\* taken now brings the view back to its end first (Pipe::typed); bytes
\* that waited did so when they were taken.
PassKey ==
    /\ Loop /\ key \in Sends
    /\ ~Withholds \/ Is("keys-past-held")
    /\ LET taken == key # "waits"
           s1 == Touched(IF key = "esc" THEN Interrupt(sc) ELSE sc)
           m1 == IF taken THEN [mem EXCEPT !.up = FALSE] ELSE mem
           back == taken /\ grid.up /\ ~mem.upd
           gr1 == IF back THEN ReadOf(m1, size) ELSE grid
           d1 == IF back THEN FALSE ELSE dirty \/ (taken /\ grid.up)
           p1 == [pp EXCEPT !.over = @ /\ ~taken]
           owed == sc.settles \/ pp.owes
       IN IF ~owed
          THEN IF taken
               THEN /\ sc' = s1 /\ BackToEnd
                    /\ UNCHANGED <<term, pics, ever, made>>
               ELSE UNCHANGED <<mem, grid, dirty, ready, sc, pp, term, pics, ever, made>>
          ELSE IF pp.kept
          THEN \* The frame kept back goes now.
               /\ Shown(pp.keptF, pp.keptCarry)
               /\ pp' = [p1 EXCEPT !.kept = FALSE, !.keptF = Blank, !.keptCarry = {},
                                   !.keptOver = FALSE, !.holds = FALSE]
               /\ sc' = s1
               /\ UNCHANGED <<mem, grid, dirty, ready, made>>
          ELSE IF Held /\ Stale
          THEN \* Pipe::frame draws nothing.
               /\ sc' = s1
               /\ pp' = p1
               /\ UNCHANGED <<mem, grid, dirty, ready, term, pics, ever, made>>
          ELSE \E sz \in Sizes, cover \in BOOLEAN, geo \in BOOLEAN, room \in BOOLEAN,
                  plan \in Plans :
               LET r == FrameAt(s1, p1, m1, gr1, d1, sz, cover, geo, room, plan)
               IN /\ mem' = r.mem /\ grid' = r.g /\ dirty' = r.dirty /\ ready' = FALSE
                  /\ sc' = r.s /\ pp' = r.pp /\ made' = r.made
                  /\ IF r.kept
                     THEN UNCHANGED <<term, pics, ever>>
                     ELSE Shown(r.f, r.carry)
    \* The frame drawn for the key was kept back, or no frame could be drawn.
    /\ key' = IF /\ ~Is("keys-past-held") /\ Withholds'
              THEN "waits" ELSE "none"
    /\ UNCHANGED <<size, rz, out, modes, alt, life>>

\* Tiles' own wheel, the loop free.
PassWheel ==
    /\ Loop /\ key \in {"up", "down"}
    /\ ~Withholds \/ Is("keys-past-held")
    /\ Wheel(key = "up")

\* `typed` between two slices of a write (`show` is None): what the person
\* sent waits while the write holds lines back or shows them; else it goes,
\* nothing drawn.
KeyMid ==
    /\ Ticking /\ out.kind # "none" /\ key # "none"
    /\ ~Holding
    /\ IF key = "waits"
       THEN /\ ~Withholds /\ key' = "none"
            /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, pp, out, term, pics,
                           modes, alt, life, ever, made>>
       ELSE IF key \in ToHarness
       THEN /\ sc' = Touched(IF key = "esc" THEN Interrupt(sc) ELSE sc)
            /\ key' = "none" /\ BackToEnd
            /\ UNCHANGED <<size, rz, out, term, pics, modes, alt, life, ever, made>>
       ELSE Wheel(key = "up")

\* Pipe::resize: the scene drops its held grid; the screen is read now, or
\* once the harness's update ends.
Resize ==
    /\ Loop /\ rz < Resizes
    /\ size' = 1 - size /\ rz' = rz + 1
    /\ sc' = [sc EXCEPT !.resized = (sc.still # 0) \/ @, !.hasSnap = FALSE]
    /\ IF ~mem.upd
       THEN grid' = Read(1 - size) /\ dirty' = FALSE /\ ready' = TRUE
       ELSE dirty' = TRUE /\ UNCHANGED <<grid, ready>>
    /\ UNCHANGED <<mem, pp, out, term, pics, modes, alt, key, life, ever, made>>

(***************************************************************************)
(* The harness, fed to the memory terminal by the loop (Pipe::feed).       *)
(***************************************************************************)
Draws(m) ==
    /\ mem' = m /\ dirty' = TRUE
    /\ UNCHANGED <<grid, ready, size, rz, sc, pp, out, term, pics, modes, alt,
                   key, life, ever, made>>

\* A row of block b; the blocks in order, each with its lines under it.
Type(b) ==
    /\ Loop /\ mem.typed[b] < Rows
    /\ IF b = 1 THEN TRUE ELSE mem.typed[b - 1] = Rows /\ mem.under[b - 1] = Lines
    /\ Draws([mem EXCEPT !.typed[b] = @ + 1, !.half = mem.upd])

\* A line under block b once it is whole.
Line(b) ==
    /\ Loop /\ mem.typed[b] = Rows /\ mem.under[b] < Lines
    /\ IF b = N THEN TRUE ELSE mem.typed[b + 1] = 0
    /\ Draws([mem EXCEPT !.under[b] = @ + 1, !.half = mem.upd])

\* Part of a screen drawn inside an update, the rest to come.
Redraw ==
    /\ Loop /\ mem.upd /\ ~mem.half
    /\ Draws([mem EXCEPT !.half = TRUE])

\* CSI ? 2026 h: a whole screen not shown yet is kept (Feeding::update).
SyncBegin ==
    /\ Loop /\ ~mem.upd
    /\ mem' = [mem EXCEPT !.upd = TRUE, !.half = FALSE, !.sync = FALSE]
    /\ IF dirty
       THEN grid' = Read(size) /\ dirty' = FALSE /\ ready' = TRUE
       ELSE UNCHANGED <<grid, dirty, ready>>
    /\ UNCHANGED <<size, rz, sc, pp, out, term, pics, modes, alt, key, life, ever, made>>

\* CSI ? 2026 l.
SyncEnd ==
    /\ Loop /\ mem.upd
    /\ mem' = [mem EXCEPT !.upd = FALSE, !.half = FALSE, !.sync = FALSE]
    /\ dirty' = (dirty \/ grid.upd)
    /\ UNCHANGED <<grid, ready, size, rz, sc, pp, out, term, pics, modes, alt, key,
                   life, ever, made>>

\* The tool returned: the card is in the cache (Deck::fresh lists it).
Arrive(b) ==
    /\ Ticking /\ b \notin pp.cached
    /\ pp' = [pp EXCEPT !.cached = @ \cup {b}, !.fresh = @ \cup {b}]
    /\ ready' = TRUE
    /\ UNCHANGED <<mem, grid, dirty, size, rz, sc, out, term, pics, modes, alt, key,
                   life, ever, made>>

(***************************************************************************)
(* The person.                                                             *)
(***************************************************************************)
Press ==
    /\ Ticking /\ key = "none"
    /\ key' \in Keys
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, pp, out, term, pics,
                   modes, alt, life, ever, made>>

(***************************************************************************)
(* Time.                                                                   *)
(***************************************************************************)
Clock(s) ==
    /\ sc' = s /\ ready' = TRUE
    /\ UNCHANGED <<mem, grid, dirty, size, rz, pp, out, term, pics, modes, alt,
                   key, life, ever, made>>

ElapseHold ==
    /\ Ticking /\ ((sc.still # 0 /\ ~sc.whole) \/ sc.ahead # 0) /\ ~sc.holdOver
    /\ Clock([sc EXCEPT !.holdOver = TRUE])
ElapseStop ==
    /\ Ticking /\ sc.stop /\ ~sc.stopOver
    /\ Clock([sc EXCEPT !.stopOver = TRUE])
ElapseSettle ==
    /\ Ticking /\ ((sc.still # 0 /\ sc.whole) \/ sc.tail # 0) /\ ~sc.settleOver
    /\ Clock([sc EXCEPT !.settleOver = TRUE])
ElapseEnt(b) ==
    /\ Ticking /\ sc.ent[b] = "on" /\ ~sc.entOver[b]
    /\ Clock([sc EXCEPT !.entOver[b] = TRUE])
ElapseSpace ==
    /\ Ticking /\ sc.opening /\ ~sc.spaceOver
    /\ Clock([sc EXCEPT !.spaceOver = TRUE])
\* SYNC_WAIT since the harness's update began.
ElapseSync ==
    /\ Ticking /\ mem.upd /\ ~mem.sync
    /\ mem' = [mem EXCEPT !.sync = TRUE]
    /\ UNCHANGED <<grid, dirty, ready, size, rz, sc, pp, out, term, pics, modes,
                   alt, key, life, ever, made>>
\* The kept frame's replaced pictures may go now.
ElapseKept ==
    /\ Ticking /\ pp.kept /\ ~pp.keptOver
    /\ pp' = [pp EXCEPT !.keptOver = TRUE]
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, out, term, pics, modes,
                   alt, key, life, ever, made>>
\* A replaced picture's tick has passed (BandSink::holds is None).
ElapseTick ==
    /\ Ticking /\ pp.holds /\ ~pp.kept
    /\ pp' = [pp EXCEPT !.holds = FALSE]
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, out, term, pics, modes,
                   alt, key, life, ever, made>>
\* A card's copy was replaced (moved, drawn anew, an entrance's step), and
\* the old one waits a tick under it before it is deleted (ADR-122).
Replace ==
    /\ Ticking /\ ~pp.holds /\ pics # {}
    /\ pp' = [pp EXCEPT !.holds = TRUE]
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, out, term, pics, modes,
                   alt, key, life, ever, made>>

(***************************************************************************)
(* The way out (mod.rs `Screen`, Pipe::leave, suspend, resume, hand_over). *)
(***************************************************************************)
\* The harness stopped itself (Ctrl-Z): what it wrote may still come.
Stop ==
    /\ life = "composed" /\ life' = "stopping"
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, pp, out, term, pics,
                   modes, alt, key, ever, made>>

\* Screen::stop: Pipe::suspend gives the terminal to the shell, every mode
\* undone and every picture deleted; nothing kept back or queued goes after.
Suspend ==
    /\ life = "stopping" /\ out.kind = "none"
    /\ life' = "stopped" /\ modes' = FALSE /\ alt' = FALSE
    /\ pics' = IF Is("suspend-keeps-pictures") THEN pics ELSE {}
    /\ pp' = IF Is("leave-keeps-kept")
             THEN [PpLeft EXCEPT !.kept = pp.kept, !.keptF = pp.keptF,
                                 !.keptCarry = pp.keptCarry, !.keptOver = pp.keptOver]
             ELSE [PpLeft EXCEPT !.owes = (pp.owes \/ (pp.kept /\ pp.reveals))
                                         /\ ~Is("stop-drops-reveal")]
    /\ term' = Gone(term)
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, out, key, ever, made>>

\* `fg`: Pipe::resume takes the terminal again; the next frame is drawn whole.
Fg ==
    /\ life = "stopped"
    /\ life' = "composed" /\ modes' = TRUE /\ alt' = TRUE
    /\ grid' = Read(size) /\ dirty' = FALSE /\ ready' = TRUE
    /\ term' = Gone(term)
    /\ UNCHANGED <<mem, size, rz, sc, pp, out, pics, key, ever, made>>

\* A signal while stopped: the terminal is the shell's already.
EndStopped ==
    /\ life = "stopped" /\ life' = "over"
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, pp, out, term, pics,
                   modes, alt, key, ever, made>>

\* The harness exits or closes, or a signal ends the session: Pipe::leave.
End ==
    /\ Loop
    /\ life' = "over" /\ modes' = FALSE /\ alt' = FALSE /\ pics' = {}
    /\ pp' = PpLeft /\ term' = Blank
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, out, key, ever, made>>

\* The pipe failed past MAX_REBUILDS: Pipe::hand_over to the painter, every
\* picture deleted, the screen cleared, the harness's modes as they are.
Fail ==
    /\ Loop
    /\ life' = "painter"
    /\ pics' = IF Is("handover-keeps-pictures") THEN pics ELSE {}
    /\ alt' = IF Main THEN FALSE ELSE alt
    /\ pp' = PpLeft /\ term' = Blank
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, out, modes, key, ever, made>>

\* kill -9: the guard puts the terminal's modes and screen back; the
\* terminal keeps the pictures in its memory.
Kill9 ==
    /\ life \in {"composed", "stopping", "stopped"}
    /\ life' = "killed" /\ modes' = FALSE /\ alt' = FALSE /\ out' = NoOut
    /\ UNCHANGED <<mem, grid, dirty, ready, size, rz, sc, pp, term, pics, key,
                   ever, made>>

Over ==
    /\ life \in {"over", "killed", "painter"}
    /\ UNCHANGED vars

Next ==
    \/ Frame \/ Land \/ Upload \/ PassKey \/ PassWheel \/ KeyMid \/ Resize
    \/ \E b \in Blocks : Type(b) \/ Line(b) \/ Arrive(b) \/ ElapseEnt(b)
    \/ Redraw \/ SyncBegin \/ SyncEnd \/ Press
    \/ ElapseHold \/ ElapseStop \/ ElapseSettle \/ ElapseSpace \/ ElapseSync
    \/ ElapseKept \/ ElapseTick \/ Replace
    \/ Ends /\ (Stop \/ Suspend \/ Fg \/ EndStopped \/ End \/ Fail \/ Kill9)
    \/ Over

Spec == Init /\ [][Next]_vars

\* Narrower bounds for CI's configs (a CONSTRAINT in CI_*.cfg): what the
\* person may send. Each leaves the model as it is and checks fewer of its
\* behaviours; the full configs send everything.
NoWheel == key \notin {"up", "down"}
NoEsc == key # "esc"
OnlyKeys == key \in {"none", "key", "waits"}

\* ENABLED <<Frame>>_vars and ENABLED <<PassKey>>_vars, as state predicates.
\* Frame's and PassKey's branches only give each variable its next value,
\* over choices that are never empty, so each is enabled exactly when its
\* guard holds; and no step of either stutters: a Frame step sets `out`, or
\* clears `ready` or `dirty`, whichever made it due, and a PassKey step
\* changes `key`, or, where what waited waits again, keeps back the frame it
\* has just drawn (`pp.kept` from FALSE to TRUE).
FrameOn == Loop /\ Due
PassKeyOn == Loop /\ key \in Sends /\ (~Withholds \/ Is("keys-past-held"))

\* The loop keeps going and time passes; what the person sent is taken
\* whenever it may be. The harness may stop typing, or hold its update, for
\* good. SF_vars(Frame) and SF_vars(PassKey) are written out with the two
\* predicates above in place of their ENABLED: TLC otherwise works out
\* ENABLED in every state by building the frame again, every choice of it,
\* which kept the first liveness runs from ending (README.md).
Fairness ==
    /\ <>[]~FrameOn \/ []<>(<<Frame>>_vars)
    /\ WF_vars(Land)
    /\ <>[]~PassKeyOn \/ []<>(<<PassKey>>_vars)
    /\ SF_vars(PassWheel)
    \* PassKey in the turn that writes the kept frame: turn_end, checked by
    \* a_key_waits_for_the_kept_frame_that_shows_the_held_lines.
    /\ SF_vars(KeyMid)
    /\ WF_vars(ElapseHold) /\ WF_vars(ElapseStop) /\ WF_vars(ElapseSettle)
    /\ WF_vars(ElapseSpace) /\ WF_vars(ElapseSync) /\ WF_vars(ElapseKept)
    /\ WF_vars(ElapseTick)
    /\ \A b \in Blocks : WF_vars(ElapseEnt(b))

FairSpec == Spec /\ Fairness

\* The session stopped with Ctrl-Z and brought back with `fg` as often as
\* the person likes, but not for ever, with no other end (Ends is FALSE).
\* In this model no clock runs while the session is stopped, so a session
\* stopped and brought back for ever would keep the clocks from running out,
\* which time does not; and one left stopped takes nothing and shows nothing.
NextStops == Next \/ Stop \/ Suspend \/ Fg
FairStopsSpec == Init /\ [][NextStops]_vars /\ Fairness /\ <>[](life = "composed")

(***************************************************************************)
(* The properties.                                                         *)
(***************************************************************************)
FrameOK(f) ==
    /\ f.show \in [Blocks -> Shows] /\ f.under \in [Blocks -> 0..Lines]
    /\ f.torn \in BOOLEAN /\ f.settle \in BOOLEAN /\ f.up \in BOOLEAN
    /\ f.drawn \in BOOLEAN

TypeOK ==
    /\ mem.typed \in [Blocks -> 0..Rows] /\ mem.under \in [Blocks -> 0..Lines]
    /\ grid.typed \in [Blocks -> 0..Rows] /\ grid.under \in [Blocks -> 0..Lines]
    /\ grid.size \in {0, 1} /\ size \in {0, 1} /\ rz \in 0..Resizes
    /\ dirty \in BOOLEAN /\ ready \in BOOLEAN
    /\ sc.still \in 0..N /\ sc.ahead \in 0..N /\ sc.tail \in 0..N
    /\ sc.fate \in [Blocks -> Fates] /\ sc.ent \in [Blocks -> Ents]
    /\ sc.refused \subseteq Blocks
    /\ sc.snap.rows \in [Blocks -> 0..Rows] /\ sc.snap.under \in [Blocks -> 0..Lines]
    /\ pp.queued \subseteq Blocks /\ pp.sent \subseteq Blocks
    /\ pp.cached \subseteq Blocks /\ pp.fresh \subseteq pp.cached
    /\ FrameOK(pp.keptF) /\ FrameOK(out.f) /\ FrameOK(term)
    /\ out.kind \in {"none", "frame", "upload"} /\ out.carry \subseteq Blocks
    /\ pics \subseteq Blocks /\ ever \subseteq Blocks
    /\ modes \in BOOLEAN /\ alt \in BOOLEAN
    /\ key \in Keys \cup {"none", "waits"} /\ life \in Lives

\* ADR-100, "A key ends the settle": a key, a paste or a click reaches the
\* harness only once the terminal shows every line a settle held under a
\* whole block: no answer is given to text that is not on screen. `settle`
\* stays on a terminal blanked by a stop or `fg` (Gone), so a key after
\* `fg` needs the frame that shows the lines first.
KeysSeeHeldLines ==
    [][(key \in Sends /\ key' = "none") => ~term'.settle]_vars

\* ADR-120: while a hold stands on its held screen, until the person stops
\* it or answers in its settle, or its time is up, no frame shows a screen
\* the harness had half drawn inside its synchronized update. A view the
\* person scrolled up into the harness's own lines shows them as they stand.
HoldOnWholeScreens == ~made.torn

\* ADR-100, "Hold and reveal": the frame that reveals a held block shows its
\* card: the card and its rows come in one frame.
RevealShowsCard == ~made.cardless

\* No card is taken away once shown: every frame of the screen's end drawn
\* from a whole screen shows every card the session has shown.
CardStays ==
    (life \in {"composed", "stopping"} /\ term.drawn /\ ~term.torn /\ ~term.up)
        => ever \subseteq CardsOf(term)

\* A card's entrance plays once: one that has played, or never will, does
\* not start again.
EntersOnce == [][\A b \in Blocks : sc.ent[b] = "over" => sc'.ent[b] = "over"]_vars

\* The terminal never shows a card whose picture it does not hold.
PlacedPicturesExist ==
    life \in {"composed", "stopping"} => CardsOf(term) \subseteq pics

\* A give-up leaves the older path a cleared screen: no picture of the
\* pipe's, and the harness's main screen back where it has one.
GaveUpCleanly ==
    life = "painter" => (pics = {} /\ ~term.drawn /\ (Main => ~alt))

\* Every end gives the terminal back: every mode undone, the alternate
\* screen left, every picture deleted; after kill -9 the guard undoes the
\* modes and the screen, and the terminal keeps the pictures in its memory.
TerminalGivenBack ==
    /\ life \in {"over", "stopped"} => (~modes /\ ~alt /\ pics = {})
    /\ life = "killed" => (~modes /\ ~alt)

\* Liveness, under FairSpec with no end: every hold ends, every entrance
\* settles, every line the harness writes is shown, and what the person
\* sends is taken. A hold is judged only at the screen's end: while the
\* person reads above, in the harness's own lines (`grid.up`), the scene
\* shows them as they stand and leaves its hold as it is (Scene::arrange
\* with `grid.up`), so a hold ends once the view is back at the end, and
\* may stand for as long as the person keeps it above.
HoldEnds == \A b \in Blocks : sc.still = b ~> (sc.still # b \/ grid.up)
EntranceEnds == \A b \in Blocks : sc.ent[b] = "on" ~> sc.ent[b] = "over"
LinesShow ==
    \A b \in Blocks : \A k \in 1..Lines : mem.under[b] >= k ~> term.under[b] >= k
KeysGo == key # "none" ~> key = "none"

=============================================================================
