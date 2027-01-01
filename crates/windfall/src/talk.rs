//! One talk: the life of its requests ([`Flow`]), and the worker and the assistant they are carried out with. The person's own talk is one; every big
//! job has one of its own. Nothing here waits: an assistant is started beside, and what is sent meanwhile goes to it when it is there.
use crate::brief;
use crate::flow::{self, Brief, Closed, Flow, How, In, Knows, Ms, Out, Ways, Who};
use crate::hands::Hands;
use std::collections::VecDeque;
use std::sync::Arc;
use wf_brain::{Brain, Cost, Event, Message, Start, Why};

/// Which talk something belongs to: 0 is the person's own.
pub type Id = u32;

pub enum FromBrain { Started(Result<Arc<dyn Brain>, (Why, String)>), Is(Event) }
impl FromBrain {
    /// Whether somebody is signed in to it, where this tells it: one that answers has let them in.
    pub fn is_signed_in(&self) -> Option<bool> {
        match self {
            FromBrain::Started(Err((Why::SignedOut, _))) | FromBrain::Is(Event::Failed(Why::SignedOut, _)) => Some(false),
            FromBrain::Is(Event::Says(_) | Event::Script { .. } | Event::ScriptEnd { .. } | Event::Over { by_us: false, .. }) => Some(true),
            _ => None,
        }
    }
}
/// The number says which start of the assistant it was: what an earlier one still says is for nobody.
pub type Tell = Arc<dyn Fn(Id, u64, FromBrain) + Send + Sync>;
/// `wf_brain::start`, or a make-believe one.
pub type Starter = Arc<dyn Fn(Start, Box<dyn Fn(Event) + Send + Sync>) -> Result<Arc<dyn Brain>, (Why, String)> + Send + Sync>;

enum Mind { None, /** With what it is to be told first. */ Starts(Option<Message>), Awake(Arc<dyn Brain>) }

/// How many of the things that were said a new assistant is told.
const EARLIER: usize = 6;

pub struct Talk {
    pub id: Id, pub flow: Flow, pub hands: Hands,
    mind: Mind, round: u64, tell: Tell, starter: Starter,
    /// Who is asked. None: nobody has been found yet.
    pub start: Option<Start>,
    /// What was said and what came of it, the latest last.
    pub said: VecDeque<(String, String)>,
    /// What the assistant should hear with the next words: that something was undone, that a job has ended.
    pub news: Vec<String>,
    /// What it should know each time: the jobs that go on beside.
    pub about: String,
    is_new: bool,
    /// It has been ready, and has not said last that nobody is signed in to it. One that goes without that would only do the same again, over and
    /// over: it is started when something is asked of it, and not before.
    is_fit: bool,
    /// Why it could not be started last, until it has been.
    pub ill: Option<(Why, String)>,
    /// One that has gone is followed by a new one at once, so that it is there when they speak.
    pub is_ready_kept: bool,
    /// When something was last sent.
    pub last: Ms,
}

impl Talk {
    pub fn new(id: Id, ways: Ways, hands: Hands, starter: Starter, tell: Tell) -> Talk {
        Talk { id, flow: Flow::new(ways), hands, mind: Mind::None, round: 0, tell, starter, start: None, said: VecDeque::new(), news: Vec::new(), about: String::new(), is_new: true, is_fit: true, ill: None, is_ready_kept: false, last: 0 }
    }
    pub fn round(&self) -> u64 { self.round }
    pub fn is_awake(&self) -> bool { !matches!(self.mind, Mind::None) }

    /// Hands on what has happened, does what is to be done with the assistant and the worker, and gives back what is for the app.
    pub fn take(&mut self, now: Ms, i: In, k: &dyn Knows) -> Vec<Out> {
        let mut coming = VecDeque::from([i]);
        let mut out = Vec::new();
        while let Some(i) = coming.pop_front() {
            for o in self.flow.take(now, i, k) {
                match o {
                    Out::Send(b) => { self.last = now; self.send(b, &mut coming); }
                    // When nobody waits for it any more, that is told by an event of its own.
                    Out::Answer { id, parts, last } => if let Mind::Awake(b) = &self.mind { let _ = b.answer(&id, flow::parts(parts), last); },
                    Out::Allow { id, yes, why } => if let Mind::Awake(b) = &self.mind { let _ = b.allow(&id, yes, if yes { "" } else if why.is_empty() { "the person said no" } else { &why }); },
                    Out::EndTurn => match &mut self.mind { Mind::Awake(b) => b.stop(), m => { if let Mind::Starts(first) = m { *first = None; } coming.push_back(In::Brain(Event::Over { cost: Cost::default(), by_us: true })); } },
                    Out::NewBrain => { let may_wake = self.is_fit || self.is_awake(); self.end_brain(); if self.is_ready_kept && may_wake { self.wake(); } }
                    Out::Work(w) => self.hands.send(&w),
                    Out::StopWork(r) => self.hands.stop(&r),
                    Out::NewWorker => { self.hands.anew(); out.push(Out::NewWorker); }
                    Out::Closed(c) => { self.remember(&c); out.push(Out::Closed(c)); }
                    o => out.push(o),
                }
            }
        }
        out
    }
    /// From the assistant, or about its start. What came of it for the flow.
    pub fn brain_says(&mut self, round: u64, m: FromBrain) -> Option<In> {
        if round != self.round { if let FromBrain::Started(Ok(b)) = m { b.end(); } return None; }
        if let Some(is) = m.is_signed_in().or(matches!(m, FromBrain::Is(Event::Ready { .. })).then_some(true)) { self.is_fit = is; }
        match m {
            FromBrain::Is(e) => { if matches!(e, Event::Gone) { self.mind = Mind::None; self.is_new = true; } Some(In::Brain(e)) }
            FromBrain::Started(Ok(b)) => {
                self.ill = None;
                match std::mem::replace(&mut self.mind, Mind::None) {
                    Mind::Starts(first) => { let r = first.map(|m| b.send(m)); self.mind = Mind::Awake(b); if let Some(Err(_)) = r { return Some(In::Brain(Event::Gone)); } }
                    // It had ended before we heard that it was there.
                    _ => b.end(),
                }
                None
            }
            FromBrain::Started(Err((why, text))) => {
                self.ill = Some((why, text.clone()));
                let was = std::mem::replace(&mut self.mind, Mind::None);
                if let Mind::Starts(Some(_)) = was { Some(In::Brain(Event::Failed(why, text))) } else { None }
            }
        }
    }

    /// Starts the assistant, so that it is there when they have finished speaking.
    pub fn wake(&mut self) {
        let (Mind::None, Some(s)) = (&self.mind, self.start.clone()) else { return };
        self.round += 1;
        (self.mind, self.is_new, self.is_fit) = (Mind::Starts(None), true, false);
        let (id, round, tell, starter) = (self.id, self.round, self.tell.clone(), self.starter.clone());
        std::thread::spawn(move || {
            let of_it = tell.clone();
            let r = starter(s, Box::new(move |e| of_it(id, round, FromBrain::Is(e))));
            tell(id, round, FromBrain::Started(r));
        });
    }
    fn send(&mut self, b: Brief, coming: &mut VecDeque<In>) {
        self.wake();
        let picture = b.picture.clone();
        let of_before: Vec<(String, String)> = if self.is_new { self.said.iter().cloned().collect() } else { Vec::new() };
        let mut news = std::mem::take(&mut self.news);
        if !self.about.is_empty() { news.push(self.about.clone()); }
        let text = brief::message(&b, &news, &of_before, &self.flow.ways.mark, wf_base::time::now());
        let m = Message { text, pictures: picture.into_iter().collect(), thought: None };
        match &mut self.mind {
            Mind::Awake(b) => { self.is_new = false; if b.send(m).is_err() { self.end_brain(); coming.push_back(In::Brain(Event::Gone)); } }
            Mind::Starts(first) => { self.is_new = false; *first = Some(m); }
            Mind::None => coming.push_back(In::Brain(Event::Failed(Why::NotThere, String::new()))),
        }
    }
    /// The assistant goes, and what it knew with it. The next one is told what was said last.
    pub fn end_brain(&mut self) {
        self.round += 1;
        self.is_new = true;
        if let Mind::Awake(b) = std::mem::replace(&mut self.mind, Mind::None) { b.end(); }
    }

    fn remember(&mut self, c: &Closed) {
        if c.words.who == Who::Other || c.words.text.trim().is_empty() || c.how == How::Replaced { return; }
        let came = match c.how { How::Well | How::Unsure if !c.answer.is_empty() => c.answer.clone(), How::Well | How::Unsure => c.acts.iter().map(|a| a.what.as_str()).collect::<Vec<_>>().join("; "), How::Stopped | How::TookOver => "(the person stopped it)".into(), _ => "(it did not work)".into() };
        // It is told to whoever is asked next, perhaps another assistant: no passwords go along.
        let clean = |t: &str| if wf_safe::holds_secret(t) { "(something with a password or a code in it)".to_string() } else { wf_base::text::one_line(t, 600) };
        self.said.push_back((clean(&c.words.text), clean(&came)));
        while self.said.len() > EARLIER { self.said.pop_front(); }
    }
}
impl Drop for Talk { fn drop(&mut self) { self.end_brain(); } }
