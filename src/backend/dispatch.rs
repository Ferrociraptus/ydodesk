//! Shared command policy and typed dispatch for transports and bounded scripts.
use super::*;
use crate::{Command, accessibility};
use tokio::time::Duration;

impl Command {
    pub(crate) fn is_read(&self) -> bool {
        use Command::*;
        matches!(
            self,
            Status {}
                | Binding {}
                | VerifyFile(_)
                | Diagnose { .. }
                | WaitPlayer { .. }
                | Observe(crate::observe::Observe { screen: false, .. })
                | Pixel(pixel::PixelSampleRequest {
                    source: Some(_),
                    screen: false,
                    ..
                })
                | Ui(_)
                | SnapshotDiff {}
                | ClientMap {}
                | App(apps::App {
                    operation: apps::Op::List | apps::Op::Search | apps::Op::Wait,
                    ..
                })
                | Capabilities {}
                | Snapshot {}
                | Players { .. }
                | Toplevels { .. }
                | WindowSearch(_)
                | Pointer {}
                | Workspaces {}
                | Outputs {}
                | Apps {}
                | Windows { .. }
                | Find(_)
                | Inspect { .. }
                | Cell { .. }
                | Expect { .. }
                | Wait { .. }
                | Values { set: None, .. }
                | Color(crate::color::Color { set: None, .. })
                | Read { .. }
        )
    }
}

impl DesktopBackend {
    pub(crate) async fn dispatch(
        &self,
        mut cmd: Command,
        control: bool,
    ) -> Result<DesktopResponse> {
        use Command::*;
        let write = !cmd.is_read();
        crate::recovery::reset();
        if (write || matches!(cmd, VerifyFile(_))) && !control {
            return Err("read_only");
        }
        let mut writer = if write {
            Some(self.writes.lock().await)
        } else {
            None
        };
        let _reader = if !write {
            Some(self.readers.acquire().await.map_err(|_| "unavailable")?)
        } else {
            None
        };
        let physical = matches!(
            cmd,
            Key { .. }
                | Keys { .. }
                | Observe(crate::observe::Observe { screen: true, .. })
                | Stream { .. }
                | Pixel(_)
                | InputSession { .. }
                | Screenshot { .. }
                | Locate(_)
                | Template { .. }
                | Move(_)
                | Drag { .. }
                | Gesture { .. }
                | Type { .. }
                | Click { .. }
                | Scroll { .. }
                | Mouse(_)
                | Strokes(_)
        );
        use std::sync::atomic::Ordering;
        if write
            && self.uncertain.load(Ordering::Acquire)
            && !matches!(
                cmd,
                Recover { .. }
                    | Observe(_)
                    | InputSession {
                        devices: input::Devices::Close
                    }
                    | Stream {
                        operation: input::stream::ScreenCastOperation::Close
                    }
            )
        {
            return Err("recovery_required");
        }
        if write
            && self.paused.load(Ordering::Acquire)
            && !matches!(
                cmd,
                Recover { .. }
                    | Observe(_)
                    | Target { clear: false, .. }
                    | WaitTarget { .. }
                    | Refocus {}
                    | Stream {
                        operation: input::stream::ScreenCastOperation::Close
                    }
                    | InputSession {
                        devices: input::Devices::Close
                    }
            )
        {
            if matches!(cmd, Target { clear: true, .. }) {
                return Err("rebind_required");
            }
            self.agent.recover().await?;
            self.paused.store(false, Ordering::Release);
        }
        // Opening holds a private connection only until the grant is committed.
        // Cancellation drops it and cannot have emitted desktop input.
        let opening = matches!(
            cmd,
            Stream {
                operation: input::stream::ScreenCastOperation::Open
            }
        );
        let budget = if physical {
            90
        } else if matches!(cmd, App(_)) {
            62
        } else if matches!(cmd, Wait { .. } | WaitTarget { .. } | WaitPlayer { .. }) {
            12
        } else {
            6
        };
        let target = self.agent.target.lock().await.clone();
        let result = crate::meter::timed(
            budget,
            matches!(
                cmd,
                Key { .. }
                    | Keys { .. }
                    | Move(_)
                    | Drag { .. }
                    | Gesture { .. }
                    | Type { .. }
                    | Click { .. }
                    | Scroll { .. }
                    | Mouse(_)
                    | Strokes(_)
            ),
            agent::TARGET.scope(target, async {
                self.agent.expand(&mut cmd).await?;
                use DesktopResponse as Reply;
                use input::{KeyboardCommand as Keyboard, PointerCommand as PointerAction};
                if matches!(
                    cmd,
                    Window { .. } | WindowGeometry(_) | WindowState(_) | Workspace { .. }
                ) {
                    input::check_unlocked().await?;
                }
                let slot = writer.as_deref_mut().ok_or("read_only");
                match cmd {
                    SnapshotDiff {} => self.ui(self.repeat_ui().await?).await.map(Reply::Ui),
                    Observe(q) => q.run(self).await.map(Reply::Observations),
                    VerifyFile(q) => q.run().await.map(Reply::FileCheck),
                    Recover {
                        window,
                        pid,
                        reviewed,
                    } => {
                        if !reviewed || pid == 0 || !self.uncertain.load(Ordering::Acquire) {
                            return Err("recovery_mismatch");
                        }
                        let binding = self.agent.reviewed(window, pid).await?;
                        self.uncertain.store(false, Ordering::Release);
                        self.paused.store(false, Ordering::Release);
                        Ok(Reply::Target(binding))
                    }
                    Ui(q) => self.ui(q).await.map(Reply::Ui),
                    Pixel(q) => Ok(Reply::Pixel(self.sample(q).await?)),
                    Stream { operation } => Ok(Reply::Stream(self.screen_cast(operation).await?)),
                    ClientMap {} => Ok(Reply::ClientMap(self.client_map().await?)),
                    Switch { window, pid } => {
                        Ok(Reply::Target(self.agent.switch(window, pid).await?))
                    }
                    Refocus {} => {
                        let reply = self.agent.refocus().await?;
                        self.paused.store(false, Ordering::Release);
                        Ok(Reply::Target(reply))
                    }
                    WaitTarget { timeout_ms } => {
                        let reply = self.agent.wait_target(timeout_ms.unwrap_or(3000)).await?;
                        self.paused.store(false, Ordering::Release);
                        Ok(Reply::Target(reply))
                    }
                    Target {
                        window,
                        pid,
                        clear,
                        recover,
                        transition,
                    } => {
                        let reply = self
                            .agent
                            .bind(window, pid, clear, recover, transition)
                            .await?;
                        self.paused.store(false, Ordering::Release);
                        Ok(Reply::Target(reply))
                    }
                    App(q) => Box::pin(apps::execute(q, &self.agent))
                        .await
                        .map(Reply::App),
                    Analyze {
                        source,
                        compare,
                        region,
                    } => vision::analyze(source, compare, region)
                        .await
                        .map(Reply::Analysis),
                    Strokes(q) => Ok(Reply::Strokes(self.strokes(q, slot?).await?)),
                    Mouse(path) => Ok(Reply::Input(self.trace(path, slot?).await?)),
                    Wait {
                        id,
                        watch,
                        text,
                        value,
                        state,
                        timeout_ms,
                    } if watch.enabled() => {
                        if id.is_some() || text.is_some() || value.is_some() || state.is_some() {
                            return Err("invalid_condition");
                        }
                        input::check_unlocked().await?;
                        Ok(Reply::Match(
                            self.watch(watch, timeout_ms.unwrap_or(1500)).await?,
                        ))
                    }
                    Status {} => Ok(Reply::Status(self.status().await)),
                    Binding {} => self.agent.binding().await.map(Reply::Binding),
                    Diagnose { pid } => Box::pin(self.diagnose(pid)).await.map(Reply::Diagnosis),
                    InputSession { devices } => {
                        Ok(Reply::Session(self.configure(slot?, devices).await?))
                    }
                    Screenshot {
                        max_edge,
                        output,
                        region,
                        element,
                        allow_full_screen,
                    } => match element {
                        Some(id) if output.is_none() && region.is_none() && max_edge.is_none() => {
                            Ok(Reply::Screenshot(
                                self.capture_element(&id, allow_full_screen).await?,
                            ))
                        }
                        None if !allow_full_screen => Ok(Reply::Screenshot(
                            self.screenshot(output, region, max_edge).await?,
                        )),
                        _ => Err("invalid_capture_options"),
                    },
                    Template { name, path } => {
                        self.templates.store(name, path).await.map(Reply::Template)
                    }
                    Locate(query) => self
                        .templates
                        .locate(query, slot?)
                        .await
                        .map(Reply::Locations),
                    Toplevels { titles } => Ok(Reply::Windows(self.toplevels(titles).await?)),
                    Window {
                        id,
                        action,
                        workspace,
                    } => Ok(Reply::WindowChange(
                        self.change_window(&id, action, workspace).await?,
                    )),
                    WindowSearch(q) => Box::pin(self.project_windows(q)).await,
                    WindowState(q) => Ok(Reply::WindowChange(self.update_window(q).await?)),
                    WindowGeometry(q) => Ok(Reply::WindowChange(self.place_window(q).await?)),
                    Pointer {} => Ok(Reply::Pointer(self.pointer_position().await?)),
                    Workspaces {} => Ok(Reply::Workspaces(self.workspaces().await?)),
                    Workspace { number } => {
                        Ok(Reply::Workspaces(self.switch_workspace(number).await?))
                    }
                    Capabilities {} | Players { .. } | WaitPlayer { .. } | Media { .. } => {
                        if write {
                            input::check_unlocked().await?;
                        }
                        services::execute(cmd).await.map(Reply::Services)
                    }
                    Outputs {} => Ok(Reply::Outputs(self.outputs().await?)),
                    Key { chord } => Ok(Reply::Input(
                        self.keyboard(slot?, Keyboard::Key { chord }).await?,
                    )),
                    Type { value, delay_ms } => Ok(Reply::Input(
                        self.keyboard(slot?, Keyboard::Type { value, delay_ms })
                            .await?,
                    )),
                    Move(m) => Ok(Reply::Input(
                        self.pointer(slot?, PointerAction::Move(m)).await?,
                    )),
                    Drag { motion, button } => Ok(Reply::Input(
                        self.pointer(slot?, PointerAction::Drag { motion, button })
                            .await?,
                    )),
                    Scroll { steps, horizontal } => Ok(Reply::Input(
                        self.pointer(slot?, PointerAction::Scroll { steps, horizontal })
                            .await?,
                    )),
                    Click {
                        button,
                        count,
                        x,
                        y,
                        space,
                    } => {
                        let slot = slot?;
                        let verified = match (x, y) {
                            (None, None) if space.is_none() => None,
                            (Some(dx), Some(dy)) => {
                                input::validate(input::InputRequest::Pointer(
                                    PointerAction::Click {
                                        button: button.clone(),
                                        count,
                                    },
                                ))?;
                                let moved = self
                                    .pointer(
                                        slot,
                                        PointerAction::Move(input::Motion {
                                            dx,
                                            dy,
                                            absolute: true,
                                            space,
                                            duration_ms: None,
                                        }),
                                    )
                                    .await?;
                                // EIS sync acknowledges dispatch. Allow the application to
                                // process the pointer enter before the button press.
                                if moved.backend == Some("kwin") {
                                    tokio::time::sleep(Duration::from_millis(25)).await;
                                }
                                moved.verified
                            }
                            _ => return Err("invalid_coordinate"),
                        };
                        let mut reply = self
                            .pointer(slot, PointerAction::Click { button, count })
                            .await?;
                        if verified.is_some() {
                            reply.verified = verified;
                        }
                        Ok(Reply::Input(reply))
                    }
                    Keys { chords, id, text } => {
                        let check = match (id, text) {
                            (None, None) => None,
                            (Some(id), Some(text)) if text.chars().count() <= 4096 => {
                                let id = self.agent.resolve(&id).await?;
                                input::check_unlocked().await?;
                                self.read(&id, 0, 1).await?.text.ok_or("not_readable")?;
                                Some((id, text))
                            }
                            _ => return Err("invalid_condition"),
                        };
                        let steps = chords
                            .split_whitespace()
                            .take(129)
                            .map(|s| input::Step::Key(s.into()))
                            .collect();
                        let request = input::InputRequest::Gesture {
                            sequence: input::Sequence(steps),
                        };
                        let receipt = input::send(slot?, request).await?;
                        if let Some((id, text)) = check {
                            let verified = self
                                .wait_for(&id, accessibility::Condition::Text(text), 1500)
                                .await
                                .map_err(|_| "outcome_unknown")?;
                            return Ok(Reply::Match(verified));
                        }
                        Ok(Reply::Input(receipt))
                    }
                    Transfer(q) => Ok(Reply::Fill(q.apply(self).await?)),
                    Gesture { sequence } => Ok(Reply::Input(
                        input::send(slot?, input::InputRequest::Gesture { sequence }).await?,
                    )),
                    _ => {
                        if write
                            || matches!(
                                cmd,
                                Expect { .. }
                                    | Values { .. }
                                    | Color(_)
                                    | Read { .. }
                                    | Inspect { .. }
                                    | Wait { .. }
                                    | Cell { .. }
                                    | Find(accessibility::Find { bounds: true, .. })
                            )
                        {
                            input::check_unlocked().await?;
                        }
                        use accessibility::{Condition, Edit, Listing};
                        match cmd {
                            Apps {} => Ok(Reply::Inventory(self.inventory(Listing::Apps).await?)),
                            Windows { pid, titles } => Ok(Reply::Inventory(
                                self.inventory(Listing::Windows { pid, titles }).await?,
                            )),
                            Snapshot {} => {
                                Ok(Reply::Inventory(self.inventory(Listing::Snapshot).await?))
                            }
                            Color(request) => Ok(Reply::Color(request.apply(self).await?)),
                            Dialog(request) => Ok(Reply::Dialog(request.apply(self).await?)),
                            Values { ids, set } => {
                                Ok(Reply::Values(self.values(&ids, set.as_deref()).await?))
                            }
                            Find(q) => Ok(Reply::Tree(self.search(q).await?)),
                            Inspect { id } => {
                                Ok(Reply::Element(Box::new(self.inspect(&id).await?)))
                            }
                            Cell { id, row, column } => {
                                Ok(Reply::Cell(Box::new(self.cell(&id, row, column).await?)))
                            }
                            Read { id, offset, limit } => Ok(Reply::Content(
                                self.read(&id, offset.unwrap_or(0), limit.unwrap_or(512))
                                    .await?,
                            )),
                            Expect { checks, timeout_ms } => Ok(Reply::Match(
                                accessibility::expect(
                                    self.access().await?,
                                    checks,
                                    timeout_ms.unwrap_or(1500),
                                )
                                .await?,
                            )),
                            Wait {
                                id,
                                text,
                                value,
                                state,
                                timeout_ms,
                                ..
                            } => {
                                let condition = match (text, value, state) {
                                    (Some(t), None, None) if t.chars().count() <= 4096 => {
                                        Condition::Text(t)
                                    }
                                    (None, Some(v), None) if v.is_finite() => Condition::Value(v),
                                    (None, None, Some(s)) if !s.is_empty() => Condition::State(s),
                                    _ => return Err("invalid_condition"),
                                };
                                Ok(Reply::Match(
                                    self.wait_for(
                                        &id.ok_or("invalid_condition")?,
                                        condition,
                                        timeout_ms.unwrap_or(1500),
                                    )
                                    .await?,
                                ))
                            }
                            Caret { id, offset } => {
                                Ok(Reply::Edit(self.edit(&id, Edit::Caret { offset }).await?))
                            }
                            SelectText { id, start, end } => Ok(Reply::Edit(
                                self.edit(&id, Edit::SelectText { start, end }).await?,
                            )),
                            SetValue { id, value } => {
                                Ok(Reply::Edit(self.edit(&id, Edit::SetValue { value }).await?))
                            }
                            Act {
                                id,
                                action,
                                expect_dialog,
                            } => Ok(Reply::Edit(
                                self.edit(
                                    &id,
                                    Edit::Act {
                                        action,
                                        expect_dialog,
                                    },
                                )
                                .await?,
                            )),
                            Focus { id } => Ok(Reply::Edit(self.edit(&id, Edit::Focus).await?)),
                            Fill(request) => Ok(Reply::Fill(request.apply(self).await?)),
                            Text { id, value } => {
                                Ok(Reply::Edit(self.edit(&id, Edit::Text { value }).await?))
                            }
                            _ => Err("invalid_command"),
                        }
                    }
                }
            }),
        )
        .await
        .unwrap_or(Err(if opening {
            "portal_timeout"
        } else if write {
            "outcome_unknown"
        } else {
            "timeout"
        }));
        if let Some(slot) = writer.as_deref_mut()
            && matches!(
                result,
                Err("outcome_unknown"
                    | "fill_unverified"
                    | "launch_ambiguous"
                    | "launch_unverified")
            )
        {
            self.uncertain.store(true, Ordering::Release);
            slot.take();
        }
        if matches!(result, Err("target_lost")) {
            self.paused.store(true, Ordering::Release);
        }
        result
    }
}
