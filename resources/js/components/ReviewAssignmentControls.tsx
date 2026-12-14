import { Form, Link } from '@inertiajs/react';
import { useState } from 'react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';

export type ReviewActivity = {
    id: number;
    review_id: number;
    detail: string;
    actor: string | null;
    created_at: string | null;
};

export default function ReviewAssignmentControls({
    path,
    canManage,
    status,
    dueDate,
    responseDue,
    requestedDue,
    replacements,
    activity,
}: {
    path: string;
    canManage: boolean;
    status: string;
    dueDate: string | null;
    responseDue: string | null;
    requestedDue: string | null;
    replacements: { id: number; name: string }[];
    activity: ReviewActivity[];
}) {
    const [action, setAction] = useState('remind');
    const dateFields = action === 'deadlines' || action === 'replace';
    return (
        <div className="grid gap-3 text-sm">
            <Link href={`${path}/conversation`} className="w-fit underline underline-offset-4">
                Review discussion
            </Link>
            {canManage && (
                <details className="rounded-md border p-3">
                    <summary className="cursor-pointer font-medium">Manage assignment</summary>
                    <Form action={`${path}/actions`} method="post" errorBag={path} className="mt-3 grid gap-3">
                        {({ errors, processing }) => (
                            <>
                                <label className="grid gap-2">
                                    Action
                                    <select
                                        name="action"
                                        value={action}
                                        onChange={(event) => setAction(event.target.value)}
                                        className="rounded-md border bg-background p-2"
                                    >
                                        <option value="remind">Send reminder</option>
                                        <option value="deadlines">Change deadlines</option>
                                        {replacements.length > 0 && <option value="replace">Replace reviewer</option>}
                                        <option value="cancel">Cancel assignment</option>
                                    </select>
                                </label>
                                {action === 'replace' && (
                                    <label className="grid gap-2">
                                        Replacement reviewer
                                        <select
                                            name="replacement_id"
                                            required
                                            defaultValue=""
                                            className="rounded-md border bg-background p-2"
                                        >
                                            <option value="">Choose a reviewer</option>
                                            {replacements.map((reviewer) => (
                                                <option key={reviewer.id} value={reviewer.id}>
                                                    {reviewer.name}
                                                </option>
                                            ))}
                                        </select>
                                        {errors.replacement_id && (
                                            <span role="alert" className="text-destructive">
                                                {errors.replacement_id}
                                            </span>
                                        )}
                                    </label>
                                )}
                                {dateFields && (
                                    <div key={action} className="grid gap-3 sm:grid-cols-2">
                                        {(status === 'invited' || action === 'replace') && (
                                            <AccountField
                                                name="response_due_date"
                                                label="Response due (UTC, optional)"
                                                type="date"
                                                defaultValue={action === 'replace' ? '' : responseDue?.slice(0, 10)}
                                                error={errors.response_due_date}
                                            />
                                        )}
                                        <AccountField
                                            name="due_date"
                                            label="Report due (UTC)"
                                            type="date"
                                            required
                                            defaultValue={(action === 'deadlines'
                                                ? requestedDue || dueDate
                                                : dueDate
                                            )?.slice(0, 10)}
                                            error={errors.due_date}
                                        />
                                    </div>
                                )}
                                {errors.action && (
                                    <p role="alert" className="text-destructive">
                                        {errors.action}
                                    </p>
                                )}
                                <Button
                                    type="submit"
                                    variant={action === 'cancel' ? 'destructive' : 'outline'}
                                    className="w-fit"
                                    disabled={processing}
                                >
                                    {action === 'remind'
                                        ? 'Send reminder'
                                        : action === 'deadlines'
                                          ? 'Save deadlines'
                                          : action === 'replace'
                                            ? 'Replace reviewer'
                                            : 'Cancel assignment'}
                                </Button>
                            </>
                        )}
                    </Form>
                </details>
            )}
            {activity.length > 0 && (
                <details>
                    <summary className="cursor-pointer font-medium">Assignment activity</summary>
                    <ul className="mt-2 grid gap-2 text-muted-foreground">
                        {activity.map((event) => (
                            <li key={event.id}>
                                {event.created_at?.slice(0, 10)} · {event.actor ?? 'Former editor'} · {event.detail}
                            </li>
                        ))}
                    </ul>
                </details>
            )}
        </div>
    );
}
