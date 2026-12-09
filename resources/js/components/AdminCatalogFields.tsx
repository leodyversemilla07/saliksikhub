import { Form } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';

export function StatusField({ active = true }: { active?: boolean }) {
    return (
        <label className="grid gap-2 text-sm">
            Status
            <select
                name="is_active"
                defaultValue={active ? '1' : '0'}
                className="rounded-md border bg-background px-3 py-2"
            >
                <option value="1">Active</option>
                <option value="0">Inactive</option>
            </select>
        </label>
    );
}

export function ImageUpload({ path, label, buttonLabel }: { path: string; label: string; buttonLabel: string }) {
    return (
        <Form action={path} method="post" resetOnSuccess={['image']} className="grid gap-4">
            {({ processing, errors }) => (
                <>
                    <AccountField
                        name="image"
                        label={label}
                        type="file"
                        accept="image/png,image/jpeg,image/webp,image/gif"
                        required
                        error={errors.image}
                    />
                    <Button type="submit" variant="outline" className="w-fit" disabled={processing}>
                        {buttonLabel}
                    </Button>
                </>
            )}
        </Form>
    );
}
