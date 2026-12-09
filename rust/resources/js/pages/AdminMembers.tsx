import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

type Member = { id: number; name: string; email: string; role: string; is_active: boolean };

const roles = [
    ['author', 'Author'],
    ['reviewer', 'Reviewer'],
    ['associate_editor', 'Associate editor'],
    ['language_editor', 'Language editor'],
    ['editor_in_chief', 'Editor-in-chief'],
    ['managing_editor', 'Managing editor'],
];

function RoleField({ value, error }: { value?: string; error?: string }) {
    return (
        <label className="grid gap-2 text-sm">
            Role
            <select
                name="role"
                required
                defaultValue={value ?? 'author'}
                className="rounded-md border bg-background px-3 py-2"
            >
                {roles.map(([role, label]) => (
                    <option key={role} value={role}>
                        {label}
                    </option>
                ))}
            </select>
            {error && (
                <span role="alert" className="text-destructive">
                    {error}
                </span>
            )}
        </label>
    );
}

export default function AdminMembers({
    journal,
    members,
    page,
    lastPage,
}: {
    journal: Journal;
    members: Member[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Journal members">
            <Link href="/admin" className="text-sm underline">
                Journal administration
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Journal members</h1>
            <Form
                action="/admin/journal-users"
                method="post"
                resetOnSuccess={['email']}
                className="mb-10 grid max-w-2xl items-end gap-4 sm:grid-cols-3"
            >
                {({ processing, errors }) => (
                    <>
                        <AccountField name="email" type="email" label="Account email" required error={errors.email} />
                        <RoleField error={errors.role} />
                        <Button type="submit" disabled={processing}>
                            Assign role
                        </Button>
                    </>
                )}
            </Form>
            {!members.length && <p className="text-muted-foreground">No role assignments on this page.</p>}
            <div className="grid gap-4">
                {members.map((member) => {
                    const path = `/admin/journal-users/${member.id}`;
                    return (
                        <Card key={member.id}>
                            <CardHeader>
                                <CardTitle>{member.name}</CardTitle>
                                <p className="text-sm text-muted-foreground">{member.email}</p>
                            </CardHeader>
                            <CardContent>
                                <Form action={path} method="put" className="flex flex-wrap items-end gap-4">
                                    {({ processing, errors }) => (
                                        <>
                                            <RoleField value={member.role} error={errors.role} />
                                            <label className="flex min-h-9 items-center gap-2 text-sm">
                                                <input
                                                    type="checkbox"
                                                    name="is_active"
                                                    value="1"
                                                    defaultChecked={member.is_active}
                                                />{' '}
                                                Active
                                            </label>
                                            <Button type="submit" disabled={processing}>
                                                Save assignment
                                            </Button>
                                        </>
                                    )}
                                </Form>
                                <Form
                                    action={path}
                                    method="delete"
                                    onBefore={() => window.confirm('Remove this role assignment?')}
                                    className="mt-4"
                                >
                                    {({ processing }) => (
                                        <Button type="submit" variant="outline" disabled={processing}>
                                            Remove assignment
                                        </Button>
                                    )}
                                </Form>
                            </CardContent>
                        </Card>
                    );
                })}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/admin/journal-users?page=${next}`} />
        </JournalLayout>
    );
}
