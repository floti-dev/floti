//! The contract every full backend passes: one set of scenarios, run once per
//! backend, with the backend as its one parameter.
//!
//! A scenario drives a host whose one backend is the backend under test, on
//! that backend's fake CLI (`test/fake-agents/<backend id>.mjs`), never the
//! real agent, and asserts in Floti's terms what the contract says every
//! backend does: rules in each of the five modes, status through a blocked
//! prompt, the conversation id and a resume, a conversation followed and
//! written to by a client that draws no terminal, a phone told of it through
//! the push relay, each of Floti's tool families
//! called, a child given a task and stopped, a child started on it from an
//! agent file by a session on Claude Code, a model and an effort from each
//! place a launch takes them, a version outside its tested range, a
//! workspace's instructions and skills, the skill Floti ships, the agent
//! titling its session, and
//! sessions started on their own messaging each other ([`scenarios`]).
//!
//! What differs by backend is only how its fake shows what it was given and
//! did: its adapter ([`subjects`]) reads the fake's run log into one shape
//! ([`subject::Run`]). A backend joins the suite with an adapter and a fake
//! CLI, and one line below: no scenario of its own.
//!
//! A scenario whose part of the contract a backend's descriptor or hook
//! binding says it does not have yet is skipped for it, saying so on
//! standard error; it is never skipped by the backend's name.
//!
//! One backend's part runs alone by naming it:
//! `--test it_agents -E 'test(contract::other_agent::)'`.

mod http;
pub mod scenarios;
mod subject;
pub(crate) mod subjects;
pub(crate) mod world;

/// The suite for one backend: a test module named `$name` running every
/// scenario against `$subject`.
macro_rules! contract_suite {
    ($name:ident, $subject:ty) => {
        mod $name {
            use super::scenarios;

            #[tokio::test(flavor = "multi_thread")]
            async fn rules_decide_each_kind_of_action_in_each_of_the_five_modes() {
                scenarios::rules_in_each_mode::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn status_is_idle_working_and_blocked_on_a_prompt_from_the_agents_own_signals() {
                scenarios::status_through_a_blocked_prompt::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn the_conversation_id_is_known_from_the_first_turn_and_a_resume_reopens_it_in_its_folder()
             {
                scenarios::conversation_and_resume::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_client_follows_a_conversation_from_its_records_and_queues_messages() {
                scenarios::conversation_followed_and_messages_queued::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_queued_message_is_given_during_the_turn_it_waits_for_when_the_client_asks() {
                scenarios::message_given_during_a_turn::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_client_reads_an_edit_as_a_diff_and_the_whole_to_do_list_after_each_change() {
                scenarios::edits_and_todos::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_client_is_told_what_runs_in_the_background_until_it_ends_or_the_session_does() {
                scenarios::background_tasks::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_session_waits_and_has_not_finished_while_something_it_started_runs() {
                scenarios::waits_on_its_own_tasks::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_client_stops_a_turn_with_the_agents_own_key_and_types_nothing_otherwise() {
                scenarios::interrupted_by_a_client::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_client_answers_a_prompt_once_and_only_the_one_that_is_open() {
                scenarios::prompt_answered_by_a_client::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_phone_that_is_not_looking_is_told_what_the_session_said_and_what_it_asks() {
                scenarios::told_on_a_phone::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_session_that_moves_to_a_new_conversation_is_told_as_a_reset() {
                scenarios::conversation_moved::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn every_floti_tool_family_answers_the_agent_under_its_own_name() {
                scenarios::every_tool_family::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_parent_gives_a_child_a_task_and_a_turn_interrupts_it_and_stops_it() {
                scenarios::child_given_a_task_and_stopped::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_wait_that_holds_up_a_turn_gives_way_to_a_message_and_a_stop_leaves_none_behind()
            {
                scenarios::wait_that_holds_up_a_turn::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_claude_code_session_starts_a_child_on_it_from_an_agent_file_and_sends_waits_and_stops()
             {
                scenarios::child_from_an_agent_file::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_model_and_an_effort_reach_it_from_the_launcher_a_profile_and_an_agent_file() {
                scenarios::model_and_effort::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_version_outside_its_tested_range_launches_with_no_warning() {
                scenarios::untested_version::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_message_is_one_turn_though_the_child_reads_it_late_with_its_submit_key() {
                scenarios::message_read_late::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn an_interrupting_message_is_one_turn_though_the_child_is_slow_back_to_its_prompt()
             {
                scenarios::interrupt_read_late::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn a_message_is_one_turn_though_the_childs_turn_end_hook_is_slow() {
                scenarios::message_behind_a_slow_turn_end_hook::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn each_instruction_file_comes_once_then_the_agents_body_then_flotis_guide() {
                scenarios::workspace_instructions::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn the_workspaces_and_the_projects_skills_are_usable_by_name() {
                scenarios::workspace_skills::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn the_artifacts_skill_reaches_a_session_a_child_and_a_resume_with_no_profile() {
                scenarios::artifacts_skill::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn it_publishes_finds_reads_and_changes_an_artifact_and_another_agent_changes_it() {
                scenarios::artifacts_across_sessions::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn the_agents_session_title_is_listed_and_a_name_given_by_hand_stays() {
                scenarios::agent_titles_its_session::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn sessions_started_on_their_own_message_each_other_with_claude_code_beside_it() {
                scenarios::peers_message_each_other::<$subject>().await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn another_session_reads_its_conversation_to_its_beginning_running_ended_and_past()
            {
                scenarios::conversation_read_by_another::<$subject>().await;
            }
        }
    };
}

contract_suite!(claude_code, super::subjects::ClaudeCode);
contract_suite!(other_agent, super::subjects::OtherAgentSubject);
contract_suite!(codex, super::subjects::Codex);
contract_suite!(antigravity, super::subjects::Antigravity);
contract_suite!(pi, super::subjects::Pi);

/// OpenCode, in the scenarios its backend is far enough along for. Its
/// conversations are not read and its models not listed yet, which every other
/// scenario needs one of.
mod opencode {
    use super::scenarios;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_model_and_an_effort_chosen_in_floti_reach_the_agent() {
        scenarios::model_and_effort::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_child_started_as_an_agent_file_runs_with_all_of_it() {
        scenarios::child_from_an_agent_file::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rules_decide_each_kind_of_action_in_each_of_the_five_modes() {
        scenarios::rules_in_each_mode::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn every_floti_tool_family_answers_the_agent_under_its_own_name() {
        scenarios::every_tool_family::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_instruction_file_comes_once_then_the_agents_body_then_flotis_guide() {
        scenarios::workspace_instructions::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_workspaces_and_the_projects_skills_are_usable_by_name() {
        scenarios::workspace_skills::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_version_outside_its_tested_range_launches_with_no_warning() {
        scenarios::untested_version::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_conversation_is_known_from_the_launch_and_resumes_in_its_folder() {
        scenarios::conversation_and_resume::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_child_is_given_a_task_and_turns_and_is_stopped() {
        scenarios::child_given_a_task_and_stopped::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_session_is_idle_working_and_waits_at_its_own_prompt() {
        scenarios::status_through_a_blocked_prompt::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_client_stops_a_turn_and_nothing_happens_otherwise() {
        scenarios::interrupted_by_a_client::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_client_answers_a_prompt_once_and_only_the_one_that_is_open() {
        scenarios::prompt_answered_by_a_client::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_phone_that_is_not_looking_is_told_what_the_session_asks() {
        scenarios::told_on_a_phone::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_queued_message_is_given_during_the_turn_it_waits_for_when_the_client_asks() {
        scenarios::message_given_during_a_turn::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_wait_that_holds_up_a_turn_gives_way_to_a_message_and_a_stop_leaves_none_behind() {
        scenarios::wait_that_holds_up_a_turn::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_message_is_one_turn_though_the_child_reads_it_late_with_its_submit_key() {
        scenarios::message_read_late::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_interrupting_message_is_one_turn_though_the_child_is_slow_back_to_its_prompt() {
        scenarios::interrupt_read_late::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_artifacts_skill_reaches_a_session_a_child_and_a_resume_with_no_profile() {
        scenarios::artifacts_skill::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_agents_session_title_is_listed_and_a_name_given_by_hand_stays() {
        scenarios::agent_titles_its_session::<super::subjects::OpenCode>().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sessions_started_on_their_own_message_each_other_with_claude_code_beside_it() {
        scenarios::peers_message_each_other::<super::subjects::OpenCode>().await;
    }
}

/// On one backend: each calls Floti's tools and ends its turns in scenarios of
/// its own, and what a phone is told of that is the host's alone.
#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_writes_reaches_a_phone_in_place_of_its_turns_end_and_a_lower_level_is_kept_to()
 {
    scenarios::agent_notifies_its_user::<subjects::ClaudeCode>().await;
}
