import { Form } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import JournalLayout from '@/layouts/JournalLayout';

const groups = [
    {
        title: 'Administrator',
        fields: [
            { name: 'firstname', label: 'First name', required: true },
            { name: 'lastname', label: 'Last name', required: true },
            { name: 'username', label: 'Username', required: true },
            { name: 'email', label: 'Email', type: 'email', required: true },
            { name: 'password', label: 'Password', type: 'password', required: true },
            { name: 'password_confirmation', label: 'Confirm password', type: 'password', required: true },
        ],
    },
    {
        title: 'Institution',
        fields: [
            { name: 'institution_name', label: 'Institution name', required: true },
            { name: 'institution_abbreviation', label: 'Abbreviation' },
            { name: 'institution_contact_email', label: 'Contact email', type: 'email' },
            { name: 'institution_address', label: 'Address' },
        ],
    },
    {
        title: 'Journal',
        fields: [
            { name: 'journal_name', label: 'Journal name', required: true },
            { name: 'journal_abbreviation', label: 'Abbreviation', required: true },
            { name: 'journal_description', label: 'Description' },
        ],
    },
    {
        title: 'Platform',
        fields: [
            { name: 'platform_name', label: 'Platform name', required: true },
            { name: 'platform_tagline', label: 'Tagline' },
            { name: 'platform_description', label: 'Description' },
            { name: 'platform_admin_email', label: 'Platform contact email', type: 'email' },
        ],
    },
];

export default function Install() {
    return (
        <JournalLayout journal={null} title="Install SaliksikHub">
            <h1 className="mb-8 font-serif text-5xl">Install SaliksikHub</h1>
            <Form
                action="/install"
                method="post"
                resetOnError={['password', 'password_confirmation']}
                className="grid max-w-3xl gap-8"
            >
                {({ errors, processing }) => (
                    <>
                        {groups.map((group) => (
                            <fieldset key={group.title} className="grid gap-4 rounded-xl border p-6 sm:grid-cols-2">
                                <legend className="px-2 font-semibold">{group.title}</legend>
                                {group.fields.map((field) => (
                                    <label className="grid content-start gap-2 text-sm" key={field.name}>
                                        {field.label}
                                        <Input
                                            name={field.name}
                                            type={field.type ?? 'text'}
                                            required={field.required}
                                            autoComplete={field.type === 'password' ? 'new-password' : undefined}
                                            minLength={field.type === 'password' ? 8 : undefined}
                                            aria-invalid={!!errors[field.name]}
                                        />
                                        {errors[field.name] && (
                                            <span className="text-destructive" role="alert">
                                                {errors[field.name]}
                                            </span>
                                        )}
                                    </label>
                                ))}
                            </fieldset>
                        ))}
                        <Button type="submit" className="w-fit" disabled={processing}>
                            Install SaliksikHub
                        </Button>
                    </>
                )}
            </Form>
        </JournalLayout>
    );
}
