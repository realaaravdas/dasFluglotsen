// Interactive first-shift tutorial: steps as data + the progression logic (F-UI-06). Port of src/tutorial.rs (the egui drawing is UI's job).
#pragma once
#include <cstddef>
#include <vector>

namespace dfl {

struct TutorialStep {
    const char* title;
    const char* body;
    const char* hint;                 // short hint of the control to use ("" = none)
    bool wait_computer_open;          // advances automatically when the ATC computer is opened
};

/** The 15 steps, in order. */
const std::vector<TutorialStep>& tutorial_steps();

/** Tutorial position state. `step` is meaningful only while `active`. Mirrors the Rust `Option<usize>`. */
class Tutorial {
public:
    bool active = false;
    size_t step = 0;

    /** Main-menu Tutorial item / pause menu "Replay tutorial" (the game starts KSFO 14:00 Clear at difficulty 0.3). */
    void start() { active = true; step = 0; }
    void skip() { active = false; }
    /** Call every frame: closes past the last step; on the "open the computer" step moves on once the computer is open. */
    void update(bool computer_open);
    /** "Next" / "Finish". Past the last step the tutorial ends. */
    void next();
    /** "Back" (not offered on step 1). Going back over a wait_computer_open step skips it. */
    void prev();
    /** Next button is replaced by "Waiting for you to open the computer..." while true. */
    bool waiting_for_computer(bool computer_open) const;
    /** Progress bar fraction (step+1)/N. */
    float progress() const;
    const TutorialStep* current() const;
};

constexpr float TUTORIAL_DIFFICULTY = 0.3f;
constexpr const char* TUTORIAL_AIRPORT = "KSFO";
constexpr float TUTORIAL_START_HOUR = 14.0f;

} // namespace dfl
