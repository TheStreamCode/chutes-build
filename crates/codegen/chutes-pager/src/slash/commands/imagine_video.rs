use agent_client_protocol as acp;
use chutes_tools::implementations::chutes::GENERATE_MEDIA_TOOL_NAME;
use chutes_tools::implementations::chutes_build::{
    IMAGINE_VIDEO_COMMAND_NAME, imagine_video_instruction,
};

use crate::slash::command::{CommandExecCtx, CommandResult, SlashCommand, slash_meta};

const REQUIRED_TOOLS: &[&str] = &[GENERATE_MEDIA_TOOL_NAME];

pub struct ImagineVideoCommand;

impl SlashCommand for ImagineVideoCommand {
    slash_meta! {
        name: IMAGINE_VIDEO_COMMAND_NAME,
        description: "Generate a video from a text description",
        usage: "/imagine-video [model] <description>",
        takes_args: true,
        arg_placeholder: "description, optionally after a model id",
        required_tools: REQUIRED_TOOLS,
    }

    fn run(&self, _ctx: &mut CommandExecCtx, args: &str) -> CommandResult {
        let args = args.trim();
        // Bare `/imagine-video` lists the live video models; a prompt generates
        // with the model the user named or one the tool picks from the catalog.
        CommandResult::InjectSkill {
            display_text: if args.is_empty() {
                "/imagine-video".to_owned()
            } else {
                format!("/imagine-video {args}")
            },
            prompt_blocks: vec![acp::ContentBlock::Text(acp::TextContent::new(
                imagine_video_instruction(args),
            ))],
            display_as_skill: false,
            scheduled_task_preview: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_generate_media_tool() {
        assert_eq!(ImagineVideoCommand.required_tools(), &["generate_media"]);
    }

    #[test]
    fn empty_prompt_lists_live_video_models() {
        let models = crate::acp::model_state::ModelState::default();
        let mut ctx = super::super::tests::make_ctx(&models);
        match ImagineVideoCommand.run(&mut ctx, "") {
            CommandResult::InjectSkill {
                display_text,
                prompt_blocks,
                ..
            } => {
                assert_eq!(display_text, "/imagine-video");
                let text = format!("{:?}", prompt_blocks[0]);
                assert!(text.contains("list_media_models"));
                assert!(text.contains("video"));
            }
            other => panic!("bare /imagine-video must list models, got {other:?}"),
        }
    }

    #[test]
    fn whitespace_prompt_lists_live_video_models() {
        let models = crate::acp::model_state::ModelState::default();
        let mut ctx = super::super::tests::make_ctx(&models);
        match ImagineVideoCommand.run(&mut ctx, "   ") {
            CommandResult::InjectSkill { prompt_blocks, .. } => {
                let text = format!("{:?}", prompt_blocks[0]);
                assert!(text.contains("list_media_models"));
                assert!(text.contains("video"));
            }
            other => panic!("whitespace must behave like empty, got {other:?}"),
        }
    }

    #[test]
    fn short_model_name_and_prompt_reach_the_instruction() {
        let models = crate::acp::model_state::ModelState::default();
        let mut ctx = super::super::tests::make_ctx(&models);
        match ImagineVideoCommand.run(&mut ctx, "wan3.0 a cat playing piano") {
            CommandResult::InjectSkill {
                display_text,
                prompt_blocks,
                display_as_skill,
                ..
            } => {
                assert_eq!(display_text, "/imagine-video wan3.0 a cat playing piano");
                assert!(!display_as_skill);
                let [acp::ContentBlock::Text(t)] = prompt_blocks.as_slice() else {
                    panic!("expected Text block, got {prompt_blocks:?}");
                };
                assert!(t.text.contains("wan3.0"));
                assert!(t.text.contains("a cat playing piano"));
                assert!(t.text.contains("kind \"video\""));
            }
            other => panic!("expected InjectSkill, got {other:?}"),
        }
    }

    #[test]
    fn prompt_only_auto_selects_a_video_model() {
        let models = crate::acp::model_state::ModelState::default();
        let mut ctx = super::super::tests::make_ctx(&models);
        match ImagineVideoCommand.run(&mut ctx, "a cat playing piano") {
            CommandResult::InjectSkill {
                display_text,
                prompt_blocks,
                ..
            } => {
                assert_eq!(display_text, "/imagine-video a cat playing piano");
                let [acp::ContentBlock::Text(t)] = prompt_blocks.as_slice() else {
                    panic!("expected Text block, got {prompt_blocks:?}");
                };
                assert!(t.text.contains("a cat playing piano"));
                assert!(t.text.contains("Omit `model`"));
                assert!(t.text.contains("generate_media"));
            }
            other => panic!("expected InjectSkill, got {other:?}"),
        }
    }
}
