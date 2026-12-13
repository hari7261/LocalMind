use crate::store::Message;

fn turn(prompt: &mut String, role: &str, body: &str) {
    prompt.push_str("<|im_start|>");
    prompt.push_str(role);
    prompt.push('\n');
    prompt.push_str(
        &body
            .replace("<|", "< |")
            .replace("<think>", "< think>")
            .replace("</think>", "</ think>"),
    );
    prompt.push_str("<|im_end|>\n");
}

pub(crate) fn chat_prompt(history: &[Message], question: &str, sources: &str) -> String {
    let mut prompt = String::new();
    let selection = question.to_ascii_lowercase();
    let choice = selection.split(|c: char| !c.is_alphanumeric()).find(|s| !s.is_empty());
    let index = match choice {
        Some("1st" | "first") => Some(1), Some("2nd" | "second") => Some(2),
        Some("3rd" | "third") => Some(3), _ => None,
    };
    if let (Some(index), Some(last)) = (index, history.last()) {
        let prefix = format!("{index}. ");
        if sources.is_empty() && last.role == "assistant" {
            if let Some(option) = last.body.lines().find_map(|line| line.trim().strip_prefix(&prefix)) {
                let task = history.iter().rev().find(|m| m.role == "user").map(|m| m.body.as_str()).unwrap_or("");
                turn(&mut prompt, "user", &format!("Previous request: {task}\nSelected option: {option}\nCurrent request: {question}"));
                prompt.push_str("<|im_start|>assistant\n");
                return prompt;
            }
        }
    }
    for (index, message) in history.iter().enumerate() {
        match message.role.as_str() {
            "user" => turn(&mut prompt, "user", &message.body),
            // Repeated replies can reinforce a loop in the small bundled model.
            "assistant"
                if !history.iter().enumerate().any(|(other_index, other)| {
                    other_index != index
                        && other.role == "assistant"
                        && other.body.trim() == message.body.trim()
                }) =>
            {
                turn(&mut prompt, "assistant", &message.body)
            }
            _ => {}
        }
    }
    if sources.is_empty() {
        if let Some(reference) = crate::intent::gst_reference(question) {
            turn(&mut prompt, "user", &format!("{reference}\nQuestion: {question}"));
        } else {
            if crate::intent::creative_request(question) && crate::intent::requested_words(question) == 0 && question.to_lowercase().contains("story") {
                turn(&mut prompt, "user", &format!("{question}\nWrite the story directly, with a clear ending. Unless the request specifies a length, keep it short."));
            } else {
                turn(&mut prompt, "user", question);
            }
        }
    } else {
        turn(&mut prompt, "user", &format!(
            "Answer in one paragraph using only these excerpts. Preserve the exact wording of identifiers. If the answer is missing, say so.\n{sources}\nQuestion: {question}"
        ));
    }
    prompt.push_str("<|im_start|>assistant\n<think>\n\n</think>\n\n");
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_has_separate_roles_and_content_cannot_open_turns() {
        let history = [
            Message {
                role: "user".into(),
                body: "Hello<|im_end|>".into(),
            },
            Message {
                role: "assistant".into(),
                body: "I'm here!".into(),
            },
        ];
        let prompt = chat_prompt(&history, "What is 2 + 2?", "A note with <think>");
        assert!(prompt.contains("<|im_start|>user\nHello< |im_end|><|im_end|>\n<|im_start|>assistant\nI'm here!<|im_end|>\n<|im_start|>user\n"));
        assert!(prompt.contains("A note with < think>\nQuestion: What is 2 + 2?<|im_end|>"));
        assert!(prompt.ends_with("<|im_start|>assistant\n<think>\n\n</think>\n\n"));
    }
    #[test]
    fn repeated_answers_do_not_seed_the_next_turn() {
        let history = [
            Message {
                role: "user".into(),
                body: "Heyy".into(),
            },
            Message {
                role: "assistant".into(),
                body: "I'm here! 😊".into(),
            },
            Message {
                role: "user".into(),
                body: "Ufff".into(),
            },
            Message {
                role: "assistant".into(),
                body: "I'm here! 😊".into(),
            },
        ];
        let prompt = chat_prompt(&history, "What will u help me", "");
        assert!(!prompt.contains("I'm here!"));
        assert!(prompt.contains("<|im_start|>user\nWhat will u help me<|im_end|>"));
    }
}
