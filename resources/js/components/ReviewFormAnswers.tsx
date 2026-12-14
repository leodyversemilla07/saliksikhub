export type ReviewQuestion = { prompt: string; required: boolean };

export type ReviewForm = { title: string; questions: ReviewQuestion[] };

export default function ReviewFormAnswers({
    form,
    answers,
}: {
    form: ReviewForm;
    answers: Record<string, string | null> | null;
}) {
    return (
        <section className="grid gap-3">
            <h3 className="font-medium">{form.title}</h3>
            <dl className="grid gap-3">
                {form.questions.map((question, index) => (
                    <div key={index}>
                        <dt className="font-medium">{question.prompt}</dt>
                        <dd className="whitespace-pre-wrap text-muted-foreground">
                            {answers?.[`q${index}`] || 'No response'}
                        </dd>
                    </div>
                ))}
            </dl>
        </section>
    );
}
