import { Link, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';
import AccountField from '@/components/AccountField';
import type { ReviewForm } from '@/components/ReviewFormAnswers';
import { Button, buttonVariants } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

type Template = ReviewForm & { id: number; is_active: boolean };

export default function AdminReviewForms({
    journal,
    forms,
    selected,
}: {
    journal: Journal;
    forms: Template[];
    selected: Template | null;
}) {
    const journalPath = `/admin/journals/${journal.id}`;
    const path = `${journalPath}/review-forms`;
    return (
        <JournalLayout journal={null} title="Review forms">
            <Link className="text-sm underline" href={`${journalPath}/edit`}>
                {journal.name} settings
            </Link>
            <h1 className="mb-7 mt-4 font-serif text-5xl">Review forms</h1>
            <div className="grid gap-6 lg:grid-cols-[15rem_minmax(0,1fr)]">
                <nav aria-label="Journal review forms" className="grid content-start gap-2">
                    <Link href={path} className={buttonVariants({ variant: 'outline', className: 'w-fit' })}>
                        New form
                    </Link>
                    <ul className="mt-2 grid gap-2 text-sm">
                        {forms.map((form) => (
                            <li key={form.id}>
                                <Link
                                    href={`${path}?form=${form.id}`}
                                    aria-current={selected?.id === form.id ? 'page' : undefined}
                                    className="block rounded-md border px-3 py-2 aria-[current=page]:bg-muted"
                                >
                                    {form.title}
                                    {!form.is_active && <span className="ml-2 text-muted-foreground">Archived</span>}
                                </Link>
                            </li>
                        ))}
                    </ul>
                </nav>
                <TemplateEditor key={selected?.id ?? 'new'} path={path} template={selected} />
            </div>
        </JournalLayout>
    );
}

function TemplateEditor({ path, template }: { path: string; template: Template | null }) {
    const form = useForm({
        title: template?.title ?? '',
        questions: template?.questions ?? [{ prompt: '', required: true }],
        is_active: template?.is_active ?? true,
    });

    function save(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (template) {
            form.put(`${path}/${template.id}`, { preserveScroll: true });
        } else {
            form.post(path);
        }
    }

    return (
        <form onSubmit={save} className="grid max-w-2xl gap-4 rounded-lg border p-4 sm:p-6">
            <h2 className="text-xl font-semibold">{template ? 'Edit form' : 'New review form'}</h2>
            <AccountField
                label="Form name"
                required
                maxLength={120}
                value={form.data.title}
                onChange={(event) => form.setData('title', event.target.value)}
                error={form.errors.title}
            />
            {form.errors.questions && (
                <p role="alert" className="text-sm text-destructive">
                    {form.errors.questions}
                </p>
            )}
            {form.data.questions.map((question, index) => (
                <fieldset key={index} className="grid gap-3 rounded-md border p-4">
                    <legend className="px-2 text-sm font-medium">Question {index + 1}</legend>
                    <AccountField
                        label="Prompt"
                        required
                        maxLength={240}
                        value={question.prompt}
                        onChange={(event) => form.setData(`questions.${index}.prompt`, event.target.value)}
                        error={form.errors[`questions.${index}.prompt`]}
                    />
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <label className="flex items-center gap-2 text-sm">
                            <input
                                type="checkbox"
                                checked={question.required}
                                onChange={(event) => form.setData(`questions.${index}.required`, event.target.checked)}
                            />
                            Require an answer
                        </label>
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            disabled={form.data.questions.length === 1}
                            onClick={() =>
                                form.setData(
                                    'questions',
                                    form.data.questions.filter((_, position) => position !== index),
                                )
                            }
                        >
                            Remove question {index + 1}
                        </Button>
                    </div>
                </fieldset>
            ))}
            <Button
                type="button"
                variant="outline"
                className="w-fit"
                disabled={form.data.questions.length >= 12}
                onClick={() => form.setData('questions', [...form.data.questions, { prompt: '', required: true }])}
            >
                Add question
            </Button>
            <label className="flex items-center gap-2 border-t pt-4 text-sm">
                <input
                    type="checkbox"
                    checked={form.data.is_active}
                    onChange={(event) => form.setData('is_active', event.target.checked)}
                />
                Available for new rounds
            </label>
            <Button className="w-fit" type="submit" disabled={form.processing}>
                Save review form
            </Button>
        </form>
    );
}
