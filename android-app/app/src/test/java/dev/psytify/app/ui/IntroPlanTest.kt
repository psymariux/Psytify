package dev.psytify.app.ui

import dev.psytify.app.design.PsytifyIntro
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The phone's opening timeline is a pure function of time (D-025): what it shows, when it holds, how it is cut short. */
class IntroPlanTest {
    private val ready = IntroPlan(reduced = false, readyMs = 0)
    private val slow = IntroPlan(reduced = false)
    private val still = IntroPlan(reduced = true, readyMs = 0)

    @Test
    fun itLastsAboutAsecondWhenTheCoreIsReady() {
        assertEquals(PsytifyIntro.HOLD_MS + PsytifyIntro.VEIL_TO_MS, ready.end)
        assertTrue("${ready.end} ms", ready.end in 900..1300)
        assertEquals(IntroPhase.DONE, ready.frameAt(ready.end).phase)
        assertEquals(IntroNext.Over, ready.next(ready.end))
    }

    @Test
    fun theWordSettlesThenItHoldsWithOneWakeUpThenTheHandOffRuns() {
        assertEquals(IntroFrame(IntroPhase.SETTLE, 0), ready.frameAt(0))
        assertEquals(IntroNext.Animate, ready.next(PsytifyIntro.WORD_TO_MS - 1))
        // The settling is over: the hold costs no frames, only one wake-up at its end.
        assertEquals(IntroNext.After(PsytifyIntro.HOLD_MS - PsytifyIntro.WORD_TO_MS), ready.next(PsytifyIntro.WORD_TO_MS))
        assertEquals(IntroFrame(IntroPhase.HAND_OFF, 0), ready.frameAt(PsytifyIntro.HOLD_MS))
        assertEquals(IntroNext.Animate, ready.next(PsytifyIntro.HOLD_MS))
    }

    @Test
    fun itHoldsForTheCoreButNeverLongerThanTheWait() {
        assertEquals(PsytifyIntro.WAIT_MS, slow.exitAt)
        assertEquals(IntroPhase.SETTLE, slow.frameAt(PsytifyIntro.WAIT_MS - 1).phase)
        assertEquals(IntroPhase.HAND_OFF, slow.frameAt(PsytifyIntro.WAIT_MS).phase)
        assertEquals(PsytifyIntro.HOLD_MS, IntroPlan(false, readyMs = 10).exitAt)
        assertEquals(PsytifyIntro.WAIT_MS, IntroPlan(false, readyMs = 99_000).exitAt)
        assertEquals(900, IntroPlan(false, readyMs = 900).exitAt)
    }

    @Test
    fun aTapStartsAQuickerHandOffAtOnceAndNeverDelaysTheRegularOne() {
        val skipped = slow.copy(skipMs = 300)
        assertEquals(300, skipped.exitAt)
        assertEquals(300 + PsytifyIntro.QUICK_MS, skipped.end)
        assertEquals(IntroFrame(IntroPhase.HAND_OFF, 0), skipped.frameAt(300))
        val last = skipped.frameAt(skipped.end - 1)
        // The hand-off's own clock runs faster, to its end.
        assertTrue(last.phase == IntroPhase.HAND_OFF && last.t in (PsytifyIntro.VEIL_TO_MS - 12)..PsytifyIntro.VEIL_TO_MS)
        assertEquals(PsytifyIntro.HOLD_MS, ready.copy(skipMs = 5000).exitAt)
    }

    @Test
    fun reducedMotionIsOneShortFadeWithNothingMoving() {
        assertEquals(IntroPhase.SETTLE, still.frameAt(0).phase)
        assertEquals(PsytifyIntro.WORD_TO_MS, still.frameAt(0).t)
        assertEquals(IntroNext.After(PsytifyIntro.REDUCED_HOLD_MS), still.next(0))
        assertEquals(IntroFrame(IntroPhase.FADE, 0), still.frameAt(PsytifyIntro.REDUCED_HOLD_MS))
        assertEquals(PsytifyIntro.REDUCED_HOLD_MS + PsytifyIntro.REDUCED_FADE_MS, still.end)
        assertTrue(PsytifyIntro.REDUCED_FADE_MS <= 200)
    }

    @Test
    fun theMarkGlidesAndShrinksFromTheSplashToTheTopBarAndLandsExactly() {
        val from = Spot(206f, 457f, 294f)
        val to = Spot(48f, 120f, 68f)
        assertEquals(from, glide(from, to, 0f))
        val landed = glide(from, to, 1f)
        assertEquals(to.x, landed.x, 1e-3f)
        assertEquals(to.y, landed.y, 1e-3f)
        assertEquals(to.side, landed.side, 1e-3f)
        val steps = (0..20).map { glide(from, to, it / 20f) }
        assertTrue(steps.zipWithNext().all { (a, b) -> b.x <= a.x && b.y <= a.y && b.side <= a.side })
    }

    @Test
    fun aSpanRunsFromNothingToAll() {
        assertEquals(listOf(0f, 0f, 0.5f, 1f, 1f), listOf(0, 100, 200, 300, 900).map { span(it, 100, 300) })
    }
}
